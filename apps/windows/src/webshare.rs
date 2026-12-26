//! Optional zero-install Quick Share-style Offline Browser Share (disabled by default).
//!
//! Lets ANY phone (Android or iPhone) scan the QR code with its built-in camera and instantly
//! send/receive multiple files, folders, ZIP batch archives, or clipboard text in Chrome/Safari
//! with zero app installation.
//!
//! Security: disabled by default, 128-bit CSPRNG token URL (`/<token>/`), bounded streaming upload
//! straight to a temp file, nested relative path sanitization + symlink refusal, non-overwriting
//! atomic `KeepBoth` / configured `ConflictPolicy` publish, batch-scoped 128-bit upload tokens
//! bound to peer IP + remaining item/byte quota + 15-minute TTL, and zero external fonts/CDNs.

#[path = "zip_stream.rs"]
mod zip_stream;

use super::*;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub(super) const WEB_PORT: u16 = 45320;
const MAX_BATCH_MANIFEST_BYTES: usize = 256 * 1024;
const MAX_BATCH_ITEMS: usize = 10_000;
const MAX_ACTIVE_WEB_BATCHES: usize = 256;
const WEB_BATCH_TTL: Duration = Duration::from_secs(15 * 60);
const IO_BUF_BYTES: usize = 1024 * 1024;

static PART_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) struct WebShareHandle {
    pub(super) url: String,
    port: u16,
    running: Arc<AtomicBool>,
}

impl WebShareHandle {
    pub(super) fn stop(&self) {
        self.running.store(false, Ordering::Release);
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }

    pub(super) fn url(&self) -> &str {
        &self.url
    }
}

#[derive(Clone, Debug)]
struct WebBatchEntry {
    peer_ip: IpAddr,
    remaining_items: usize,
    remaining_bytes: u64,
    expires_at: Instant,
}

#[derive(Default)]
struct WebBatchMap {
    entries: HashMap<String, WebBatchEntry>,
}

impl WebBatchMap {
    fn prune_expired(&mut self, now: Instant) {
        self.entries.retain(|_, v| now < v.expires_at);
    }

    fn insert(
        &mut self,
        batch_id: String,
        peer_ip: IpAddr,
        item_count: usize,
        total_bytes: u64,
        now: Instant,
    ) {
        self.prune_expired(now);
        if self.entries.len() >= MAX_ACTIVE_WEB_BATCHES {
            if let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.expires_at)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&oldest_key);
            }
        }
        let expires_at = now.checked_add(WEB_BATCH_TTL).unwrap_or(now);
        self.entries.insert(
            batch_id,
            WebBatchEntry {
                peer_ip,
                remaining_items: item_count,
                remaining_bytes: total_bytes,
                expires_at,
            },
        );
    }

    fn consume_upload(&mut self, batch_id: &str, peer_ip: IpAddr, size: u64, now: Instant) -> bool {
        self.prune_expired(now);
        let Some(entry) = self.entries.get_mut(batch_id) else {
            return false;
        };
        if entry.peer_ip != peer_ip
            || now >= entry.expires_at
            || entry.remaining_items == 0
            || size > entry.remaining_bytes
        {
            return false;
        }
        entry.remaining_items = entry.remaining_items.saturating_sub(1);
        entry.remaining_bytes = entry.remaining_bytes.saturating_sub(size);
        if entry.remaining_items == 0 {
            self.entries.remove(batch_id);
        }
        true
    }
}

pub(super) fn start_web_share(
    app: Arc<Mutex<SharedApp>>,
    identity: &DeviceIdentity,
) -> std::result::Result<WebShareHandle, String> {
    let mut chosen: Option<(TcpListener, u16)> = None;
    let mut last_err = String::new();
    for port in [WEB_PORT, 45321, 45322, 45323, 0] {
        match TcpListener::bind(("0.0.0.0", port)) {
            Ok(l) => match l.local_addr() {
                Ok(addr) => {
                    chosen = Some((l, addr.port()));
                    break;
                }
                Err(e) => last_err = e.to_string(),
            },
            Err(e) => last_err = e.to_string(),
        }
    }
    let Some((listener, port)) = chosen else {
        return Err(format!("Cannot start Browser Share: {last_err}"));
    };
    let ips = phone::lan_ipv4_list(port);
    let primary_ip = ips
        .first()
        .cloned()
        .unwrap_or_else(|| "127.0.0.1".to_owned());
    let token_bytes = identity.random_bytes::<16>().map_err(|e| e.to_string())?;
    let token = phone::hex(&token_bytes);
    let url = format!("http://{primary_ip}:{port}/{token}/");
    let running = Arc::new(AtomicBool::new(true));
    let r_flag = running.clone();
    let tok_srv = token.clone();
    let batches = Arc::new(Mutex::new(WebBatchMap::default()));

    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if !r_flag.load(Ordering::Acquire) {
                break;
            }
            let a = app.clone();
            let tok = tok_srv.clone();
            let b = batches.clone();
            thread::spawn(move || {
                let _ = handle_http(stream, &tok, &a, &b, |owner, msg| {
                    phone::confirm_owned(owner, msg)
                });
            });
        }
    });

    Ok(WebShareHandle { url, port, running })
}

fn respond(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let hdr = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(hdr.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn render_page(token: &str, pc_name: &str, files: &[(String, u64)], downloads_dir: &str) -> String {
    let total_bytes: u64 = files
        .iter()
        .fold(0u64, |acc, (_, sz)| acc.saturating_add(*sz));
    let queue_summary = if files.is_empty() {
        String::new()
    } else {
        let noun = if files.len() == 1 { "item" } else { "items" };
        format!(
            "<div class='qsum'><span>{} {noun} &middot; {}</span><a class='btn dlall' href='/{token}/download-all'>Download All (.zip)</a></div>",
            files.len(),
            format_bytes(total_bytes)
        )
    };
    let dl_items = if files.is_empty() {
        "<div class='empty'>Select or drop files or folders on Windows to download them here.</div>"
            .to_owned()
    } else {
        files
            .iter()
            .enumerate()
            .map(|(i, (name, sz))| {
                format!(
                    "<a class='frow' href='/{token}/download?i={i}'><span class='fi'>&#128196;</span><span class='fn'><b>{}</b><small>{}</small></span><span class='dl'>Download</span></a>",
                    escape_html(name),
                    format_bytes(*sz)
                )
            })
            .collect::<Vec<_>>()
            .join("")
    };
    let initial = pc_name
        .chars()
        .next()
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('P');
    format!(
        r#"<!doctype html><html lang='en'><head><meta charset='utf-8'>
<meta name='viewport' content='width=device-width,initial-scale=1'>
<title>RustLink &middot; Offline Share</title>
<style>
*{{box-sizing:border-box}}body{{margin:0;padding:22px 16px 40px;font-family:system-ui,-apple-system,Segoe UI,Roboto,sans-serif;background:radial-gradient(circle at 50% 0%,#1f1645 0%,#09080f 55%);color:#f6f4ff;min-height:100vh}}
.wrap{{max-width:480px;margin:0 auto}}
.hero{{text-align:center;padding:8px 0 18px}}
.logo-ring{{width:78px;height:78px;border-radius:24px;margin:0 auto 12px;background:#151128;border:1px solid #392e66;display:flex;align-items:center;justify-content:center;box-shadow:0 0 0 8px rgba(109,74,255,.14),0 0 32px rgba(109,74,255,.32);animation:pulse 2.6s infinite}}
@keyframes pulse{{0%,100%{{box-shadow:0 0 0 7px rgba(109,74,255,.16),0 0 26px rgba(109,74,255,.28)}}50%{{box-shadow:0 0 0 14px rgba(109,74,255,.06),0 0 40px rgba(139,92,246,.38)}}}}
.word{{font-size:13px;font-weight:700;letter-spacing:.08em;text-transform:uppercase;color:#a78bfa;margin-bottom:4px}}
h1{{margin:0;font-size:22px;font-weight:700}}.sub{{color:#a098c0;font-size:13px;margin:5px 0 0}}
.dot{{display:inline-block;width:8px;height:8px;border-radius:50%;background:#22c55e;margin-right:6px;box-shadow:0 0 8px rgba(34,197,94,.7)}}
.card{{background:#12101c;border-radius:22px;padding:18px;margin-bottom:14px;border:1px solid #2c2544;box-shadow:0 12px 32px rgba(0,0,0,.35)}}
.drop{{display:block;border:1.5px dashed #6d4aff;border-radius:18px;padding:22px 14px;text-align:center;cursor:pointer;background:rgba(109,74,255,.07);transition:.15s}}
.drop.over{{background:rgba(109,74,255,.2);border-color:#a78bfa}}
.drop b{{display:block;font-size:16px;margin-top:8px;color:#f6f4ff}}.drop small{{color:#a098c0;font-size:12px}}
.up-ic{{width:48px;height:48px;border-radius:50%;margin:0 auto;background:linear-gradient(135deg,#7c5cff,#5534e6);color:#fff;display:flex;align-items:center;justify-content:center;font-size:22px;font-weight:700;box-shadow:0 6px 18px rgba(109,74,255,.45)}}
input[type=file]{{display:none}}
.btn{{display:inline-block;width:100%;border:0;border-radius:14px;padding:12px 16px;font-size:14px;font-weight:700;cursor:pointer;background:linear-gradient(135deg,#7c5cff,#5b38ee);color:#fff;margin-top:10px;text-align:center;text-decoration:none;transition:.15s}}
.btn:hover{{filter:brightness(1.08)}}
.btn.sec{{background:#1d1831;color:#e9e5ff;border:1px solid #2f284c}}.btn.warn{{background:#dc2626;color:#fff}}.btn:disabled{{opacity:.5;cursor:not-allowed}}
.row{{display:flex;gap:8px}}.row .btn{{flex:1}}
.qsum{{display:flex;align-items:center;justify-content:space-between;gap:10px;margin-bottom:8px;font-size:13px;color:#c9c3e6}}
.dlall{{width:auto;margin-top:0;padding:8px 14px;font-size:13px;background:#22c55e;color:#052e16}}
.frow{{display:flex;align-items:center;gap:10px;padding:10px 12px;border-radius:14px;background:#1a1628;border:1px solid #282240;color:#f6f4ff;text-decoration:none;margin-top:8px}}
.fi{{font-size:20px}}.fn{{flex:1;min-width:0}}.fn b{{display:block;font-size:13px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}.fn small{{color:#a098c0;font-size:12px}}
.dl{{background:#22c55e;color:#052e16;font-size:12px;font-weight:700;padding:6px 12px;border-radius:999px}}
.empty{{color:#a098c0;font-size:13px;padding:6px 0}}
h2{{margin:0 0 8px;font-size:15px;color:#e9e5ff;font-weight:600}}
textarea{{width:100%;border-radius:14px;border:1px solid #2c2544;background:#0e0c18;color:#f6f4ff;padding:11px;font-size:14px;resize:vertical}}
progress{{width:100%;height:8px;margin-top:8px;accent-color:#7c5cff;display:none}}
#msg{{text-align:center;font-size:13px;color:#22c55e;margin-top:8px;min-height:18px}}
.uitem{{font-size:12px;color:#c9c3e6;display:flex;justify-content:space-between;gap:8px;padding:5px 0;border-bottom:1px solid rgba(167,139,250,.12)}}
.uitem span:first-child{{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
#ulist{{max-height:140px;overflow-y:auto;margin-top:8px}}
.foot{{text-align:center;color:#787098;font-size:11px;margin-top:12px}}
</style></head><body><div class='wrap'>
<div class='hero'>
<div class='logo-ring'><svg width='44' height='44' viewBox='0 0 108 108' fill='none' aria-label='{initial}'><path d='M29 24 L68 24 C80 24 85 32 82 43 C79 51 73 57 63 59 L79 84 L61 84 L48 61 L41 61 L35 84 L20 84 L26 60 L37 60 L40 48 L59 48 C64 48 67 45 68 41 C68.5 38 66 36 61 36 L40 36 L43 24 Z' fill='#8b6cff'/><path d='M22 46 L46 46 L42 54 L20 54 Z' fill='#c4b5fd'/></svg></div>
<div class='word'>RustLink</div>
<h1>{}</h1>
<p class='sub'><span class='dot'></span>Connected on Wi-Fi &middot; Local &amp; private</p>
</div>
<div class='card'>
<div id='dz' class='drop' onclick="document.getElementById('f').click()">
<div class='up-ic'>&#8593;</div>
<b>Drag &amp; drop files or tap to send</b>
<small>Single approval per batch &middot; Nested folders preserved</small>
</div>
<div class='row'>
<button type='button' class='btn' onclick="document.getElementById('f').click()">Choose Files</button>
<button type='button' class='btn sec' onclick="document.getElementById('d').click()">Choose Folder</button>
</div>
<input id='f' type='file' multiple onchange='startFiles(this.files)'>
<input id='d' type='file' webkitdirectory multiple onchange='startFiles(this.files)'>
<progress id='pr' value='0' max='100'></progress>
<progress id='fpr' value='0' max='100'></progress>
<div class='row' id='act' style='display:none'>
<button type='button' id='cbtn' class='btn warn' onclick='cancelUpload()'>Cancel</button>
<button type='button' id='rbtn' class='btn sec' style='display:none' onclick='retryFailed()'>Retry Failed</button>
</div>
<div id='msg'></div>
<div id='ulist'></div>
</div>
<div class='card'><h2>From {}</h2>{queue_summary}{dl_items}</div>
<div class='card'><h2>Clipboard</h2>
<textarea id='tx' rows='2' placeholder='Paste text or link...'></textarea>
<div class='row'><button type='button' class='btn' onclick='sendTxt()'>Send</button><button type='button' class='btn sec' onclick='getTxt()'>Get from PC</button></div>
</div>
<div class='foot'>Saves to {} &middot; Zero cloud &middot; Zero ads</div>
</div><script>
const TOKEN='{token}';
const MAX_MANIFEST=200000;
const MAX_CHUNK_ITEMS=10000;
let activeXhr=null,cancelled=false,failedQueue=[];
const dz=document.getElementById('dz');
dz.addEventListener('dragover',e=>{{e.preventDefault();dz.classList.add('over');}});
dz.addEventListener('dragleave',()=>dz.classList.remove('over'));
dz.addEventListener('drop',async e=>{{
  e.preventDefault();dz.classList.remove('over');
  const items=e.dataTransfer&&e.dataTransfer.items;
  if(items&&items.length&&items[0].webkitGetAsEntry){{
    const list=[];
    const walk=async(entry,prefix)=>{{
      if(entry.isFile){{
        await new Promise(res=>entry.file(f=>{{list.push({{file:f,rel:prefix?prefix+'/'+f.name:f.name}});res();}},()=>res()));
      }}else if(entry.isDirectory){{
        const reader=entry.createReader();
        const sub=prefix?prefix+'/'+entry.name:entry.name;
        const readAll=async()=>{{
          const batch=await new Promise(res=>reader.readEntries(res,()=>res([])));
          if(!batch||!batch.length)return;
          for(const ch of batch)await walk(ch,sub);
          await readAll();
        }};
        await readAll();
      }}
    }};
    for(const it of items){{const en=it.webkitGetAsEntry();if(en)await walk(en,'');}}
    if(list.length)await runUpload(list);
    return;
  }}
  if(e.dataTransfer&&e.dataTransfer.files)await startFiles(e.dataTransfer.files);
}});
function startFiles(fileList){{
  const list=[];
  for(const f of fileList){{
    const rel=(f.webkitRelativePath&&f.webkitRelativePath.length)?f.webkitRelativePath:f.name;
    list.push({{file:f,rel:rel}});
  }}
  document.getElementById('f').value='';document.getElementById('d').value='';
  if(list.length)return runUpload(list);
}}
function fmtBytes(n){{
  if(n<1024)return n+' B';
  if(n<1048576)return (n/1024).toFixed(1)+' KiB';
  if(n<1073741824)return (n/1048576).toFixed(1)+' MiB';
  return (n/1073741824).toFixed(2)+' GiB';
}}
function chunkEntries(list){{
  const chunks=[];let cur=[],approx=16;
  for(const it of list){{
    const est=JSON.stringify({{name:it.rel,size:it.file.size}}).length+2;
    if(cur.length&&(cur.length>=MAX_CHUNK_ITEMS||approx+est>MAX_MANIFEST)){{
      chunks.push(cur);cur=[];approx=16;
    }}
    cur.push(it);approx+=est;
  }}
  if(cur.length)chunks.push(cur);
  return chunks;
}}
function cancelUpload(){{
  cancelled=true;
  if(activeXhr){{try{{activeXhr.abort();}}catch(_){{}}}}
}}
function retryFailed(){{
  if(failedQueue.length){{const todo=failedQueue.slice();failedQueue=[];runUpload(todo);}}
}}
async function runUpload(list){{
  const msg=document.getElementById('msg'),pr=document.getElementById('pr'),fpr=document.getElementById('fpr');
  const act=document.getElementById('act'),cbtn=document.getElementById('cbtn'),rbtn=document.getElementById('rbtn');
  const ulist=document.getElementById('ulist');
  cancelled=false;failedQueue=[];
  pr.style.display='block';fpr.style.display='block';act.style.display='flex';
  cbtn.disabled=false;rbtn.style.display='none';
  ulist.textContent='';
  const rows=[];
  for(const it of list){{
    const d=document.createElement('div');d.className='uitem';
    const n=document.createElement('span');n.textContent=it.rel;
    const s=document.createElement('span');s.textContent='Queued ('+fmtBytes(it.file.size)+')';
    d.appendChild(n);d.appendChild(s);ulist.appendChild(d);rows.push(s);
  }}
  const totalBytes=list.reduce((a,b)=>a+b.file.size,0);
  let doneBytes=0,okCount=0,globalIdx=0;
  const chunks=chunkEntries(list);
  for(const chunk of chunks){{
    if(cancelled){{
      for(let k=globalIdx;k<list.length;k++){{failedQueue.push(list[k]);rows[k].textContent='Cancelled';}}
      break;
    }}
    msg.textContent='Waiting for Windows approval...';
    let batchId='';
    try{{
      const resp=await fetch('/'+TOKEN+'/batch-begin',{{
        method:'POST',
        headers:{{'Content-Type':'application/json'}},
        body:JSON.stringify({{items:chunk.map(it=>({{name:it.rel,size:it.file.size}}))}})
      }});
      if(!resp.ok){{
        const errTxt=await resp.text();
        for(let k=0;k<chunk.length;k++){{failedQueue.push(chunk[k]);rows[globalIdx+k].textContent='Declined';}}
        globalIdx+=chunk.length;
        msg.textContent=errTxt||'Batch declined on Windows';
        continue;
      }}
      const data=await resp.json();
      batchId=data.batch_id||'';
    }}catch(_){{
      for(let k=0;k<chunk.length;k++){{failedQueue.push(chunk[k]);rows[globalIdx+k].textContent='Failed';}}
      globalIdx+=chunk.length;
      msg.textContent='Connection interrupted';
      continue;
    }}
    for(let k=0;k<chunk.length;k++){{
      const idx=globalIdx+k,it=chunk[k];
      if(cancelled){{failedQueue.push(it);rows[idx].textContent='Cancelled';continue;}}
      rows[idx].textContent='Sending...';fpr.value=0;
      const status=await new Promise(res=>{{
        const x=new XMLHttpRequest();activeXhr=x;
        x.open('POST','/'+TOKEN+'/upload?batch='+encodeURIComponent(batchId)+'&name='+encodeURIComponent(it.rel));
        x.upload.onprogress=e=>{{
          if(e.lengthComputable){{
            const fp=e.total?Math.round(e.loaded*100/e.total):100;
            fpr.value=fp;
            const agg=totalBytes?Math.round((doneBytes+e.loaded)*100/totalBytes):100;
            pr.value=agg;
            msg.textContent='Sending '+(idx+1)+'/'+list.length+' ('+agg+'%): '+it.rel;
          }}
        }};
        x.onload=()=>{{activeXhr=null;res(x.status===200?'ok':(x.responseText||'HTTP '+x.status));}};
        x.onerror=()=>{{activeXhr=null;res('Connection interrupted');}};
        x.onabort=()=>{{activeXhr=null;res('Cancelled');}};
        x.send(it.file);
      }});
      if(status==='ok'){{
        okCount++;doneBytes+=it.file.size;
        rows[idx].textContent='Saved';fpr.value=100;
        pr.value=totalBytes?Math.round(doneBytes*100/totalBytes):100;
      }}else{{
        failedQueue.push(it);rows[idx].textContent=status;
      }}
    }}
    globalIdx+=chunk.length;
  }}
  cbtn.disabled=true;
  if(failedQueue.length)rbtn.style.display='inline-block';
  msg.textContent=cancelled
    ? 'Cancelled ('+okCount+'/'+list.length+' saved)'
    : 'Saved '+okCount+'/'+list.length+' item(s) to PC';
}}
async function sendTxt(){{
  const t=document.getElementById('tx').value;const msg=document.getElementById('msg');
  if(!t){{msg.textContent='Paste or type text first';return;}}
  const r=await fetch('/'+TOKEN+'/clip',{{method:'POST',body:t}});msg.textContent=await r.text();
}}
async function getTxt(){{
  const r=await fetch('/'+TOKEN+'/clip');const t=await r.text();
  document.getElementById('tx').value=t;document.getElementById('msg').textContent=r.ok?'Loaded PC clipboard':'PC clipboard is empty';
}}
</script></body></html>"#,
        escape_html(pc_name),
        escape_html(pc_name),
        escape_html(downloads_dir)
    )
}

#[derive(Debug, Clone)]
struct BatchManifestItem {
    name: String,
    size: u64,
}

enum JsonVal {
    Other,
    Num(u64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

struct JsonParser<'a> {
    src: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a [u8]) -> Self {
        Self { src, pos: 0 }
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.src.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.src.get(self.pos).copied()
    }

    fn parse_val(&mut self, depth: u8) -> Result<JsonVal, ()> {
        if depth > 8 {
            return Err(());
        }
        match self.peek() {
            Some(b'{') => self.parse_obj(depth.saturating_add(1)),
            Some(b'[') => self.parse_arr(depth.saturating_add(1)),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') => {
                if self.src.get(self.pos..self.pos.saturating_add(4)) == Some(b"true") {
                    self.pos = self.pos.saturating_add(4);
                    Ok(JsonVal::Other)
                } else {
                    Err(())
                }
            }
            Some(b'f') => {
                if self.src.get(self.pos..self.pos.saturating_add(5)) == Some(b"false") {
                    self.pos = self.pos.saturating_add(5);
                    Ok(JsonVal::Other)
                } else {
                    Err(())
                }
            }
            Some(b'n') => {
                if self.src.get(self.pos..self.pos.saturating_add(4)) == Some(b"null") {
                    self.pos = self.pos.saturating_add(4);
                    Ok(JsonVal::Other)
                } else {
                    Err(())
                }
            }
            Some(b'0'..=b'9') => self.parse_u64().map(JsonVal::Num),
            _ => Err(()),
        }
    }

    fn parse_u64(&mut self) -> Result<u64, ()> {
        let start = self.pos;
        while let Some(&b) = self.src.get(self.pos) {
            if b.is_ascii_digit() {
                self.pos = self.pos.saturating_add(1);
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(());
        }
        let s = std::str::from_utf8(&self.src[start..self.pos]).map_err(|_| ())?;
        s.parse::<u64>().map_err(|_| ())
    }

    fn parse_hex4(&mut self) -> Result<u16, ()> {
        let slice = self
            .src
            .get(self.pos..self.pos.saturating_add(4))
            .ok_or(())?;
        self.pos = self.pos.saturating_add(4);
        let s = std::str::from_utf8(slice).map_err(|_| ())?;
        u16::from_str_radix(s, 16).map_err(|_| ())
    }

    fn parse_str(&mut self) -> Result<String, ()> {
        if self.src.get(self.pos).copied() != Some(b'"') {
            return Err(());
        }
        self.pos = self.pos.saturating_add(1);
        let mut out = String::new();
        while let Some(&b) = self.src.get(self.pos) {
            if b == b'"' {
                self.pos = self.pos.saturating_add(1);
                return Ok(out);
            }
            if b == b'\\' {
                self.pos = self.pos.saturating_add(1);
                let esc = self.src.get(self.pos).copied().ok_or(())?;
                self.pos = self.pos.saturating_add(1);
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if let Some(ch) = char::from_u32(u32::from(code)) {
                            out.push(ch);
                        } else if (0xD800..=0xDBFF).contains(&code) {
                            if self.src.get(self.pos..self.pos.saturating_add(2)) != Some(b"\\u") {
                                return Err(());
                            }
                            self.pos = self.pos.saturating_add(2);
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err(());
                            }
                            let cp = 0x10000u32
                                .saturating_add(u32::from(code.saturating_sub(0xD800)) << 10)
                                .saturating_add(u32::from(low.saturating_sub(0xDC00)));
                            let ch = char::from_u32(cp).ok_or(())?;
                            out.push(ch);
                        } else {
                            return Err(());
                        }
                    }
                    _ => return Err(()),
                }
            } else if b < 0x20 {
                return Err(());
            } else {
                let start = self.pos;
                while let Some(&c) = self.src.get(self.pos) {
                    if c == b'"' || c == b'\\' || c < 0x20 {
                        break;
                    }
                    self.pos = self.pos.saturating_add(1);
                }
                let chunk = std::str::from_utf8(&self.src[start..self.pos]).map_err(|_| ())?;
                out.push_str(chunk);
            }
        }
        Err(())
    }

    fn parse_arr(&mut self, depth: u8) -> Result<JsonVal, ()> {
        if self.src.get(self.pos).copied() != Some(b'[') {
            return Err(());
        }
        self.pos = self.pos.saturating_add(1);
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val(depth)?);
            match self.peek() {
                Some(b',') => self.pos = self.pos.saturating_add(1),
                Some(b']') => {
                    self.pos = self.pos.saturating_add(1);
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_obj(&mut self, depth: u8) -> Result<JsonVal, ()> {
        if self.src.get(self.pos).copied() != Some(b'{') {
            return Err(());
        }
        self.pos = self.pos.saturating_add(1);
        let mut fields = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos = self.pos.saturating_add(1);
            return Ok(JsonVal::Obj(fields));
        }
        loop {
            self.skip_ws();
            let key = self.parse_str()?;
            if self.peek() != Some(b':') {
                return Err(());
            }
            self.pos = self.pos.saturating_add(1);
            let val = self.parse_val(depth)?;
            fields.push((key, val));
            match self.peek() {
                Some(b',') => self.pos = self.pos.saturating_add(1),
                Some(b'}') => {
                    self.pos = self.pos.saturating_add(1);
                    return Ok(JsonVal::Obj(fields));
                }
                _ => return Err(()),
            }
        }
    }
}

fn parse_batch_manifest(body: &[u8]) -> Result<Vec<BatchManifestItem>, &'static str> {
    let mut parser = JsonParser::new(body);
    let root = parser.parse_val(0).map_err(|()| "Invalid JSON manifest")?;
    if parser.peek().is_some() {
        return Err("Trailing JSON data");
    }
    let arr = match root {
        JsonVal::Arr(a) => a,
        JsonVal::Obj(fields) => {
            let mut found = None;
            for (k, v) in fields {
                if k == "items" {
                    if let JsonVal::Arr(a) = v {
                        found = Some(a);
                    }
                    break;
                }
            }
            found.ok_or("Missing items array")?
        }
        _ => return Err("Expected JSON object or array"),
    };
    if arr.is_empty() || arr.len() > MAX_BATCH_ITEMS {
        return Err("Batch item count out of bounds");
    }
    let mut out = Vec::with_capacity(arr.len());
    for elem in arr {
        let JsonVal::Obj(fields) = elem else {
            return Err("Invalid batch item");
        };
        let mut name = None;
        let mut size = None;
        for (k, v) in fields {
            match (k.as_str(), v) {
                ("name" | "path", JsonVal::Str(s)) => name = Some(s),
                ("size", JsonVal::Num(n)) => size = Some(n),
                _ => {}
            }
        }
        let name = name.ok_or("Missing item name")?;
        let size = size.ok_or("Missing item size")?;
        out.push(BatchManifestItem { name, size });
    }
    Ok(out)
}

#[derive(Default)]
struct HttpHeaders {
    content_length: Option<u64>,
    invalid_content_length: bool,
    is_chunked: bool,
}

fn read_http_headers(reader: &mut BufReader<TcpStream>) -> std::io::Result<HttpHeaders> {
    let mut hdrs = HttpHeaders::default();
    let mut line_count = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        line_count = line_count.saturating_add(1);
        if line_count > 128 {
            hdrs.invalid_content_length = true;
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let val = v.trim();
            if k.eq_ignore_ascii_case("content-length") {
                match val.parse::<u64>() {
                    Ok(parsed) => {
                        if let Some(prev) = hdrs.content_length {
                            if prev != parsed {
                                hdrs.invalid_content_length = true;
                            }
                        } else {
                            hdrs.content_length = Some(parsed);
                        }
                    }
                    Err(_) => hdrs.invalid_content_length = true,
                }
            } else if k.eq_ignore_ascii_case("transfer-encoding")
                && val.to_ascii_lowercase().contains("chunked")
            {
                hdrs.is_chunked = true;
            }
        }
    }
    Ok(hdrs)
}

fn query_param<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(v);
            }
        }
    }
    None
}

fn handle_http<F>(
    stream: TcpStream,
    token: &str,
    app: &Arc<Mutex<SharedApp>>,
    batches: &Arc<Mutex<WebBatchMap>>,
    mut confirm: F,
) -> std::result::Result<(), Box<dyn std::error::Error>>
where
    F: FnMut(usize, &str) -> bool,
{
    rustlink_transport::tune_std_tcp_stream(&stream);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(60)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
    let peer = stream.peer_addr()?.ip();
    let mut reader = BufReader::with_capacity(IO_BUF_BYTES, stream.try_clone()?);
    let mut req_line = String::new();
    if reader.read_line(&mut req_line)? == 0 {
        return Ok(());
    }
    let parts: Vec<&str> = req_line.split_whitespace().collect();
    if parts.len() < 2 {
        let mut s = reader.into_inner();
        let _ = respond(&mut s, "400 Bad Request", "text/plain", b"Bad Request");
        return Ok(());
    }
    let method = parts[0];
    let raw_target = parts[1];
    let hdrs = read_http_headers(&mut reader)?;

    let prefix = format!("/{token}");
    let Some(rest) = raw_target.strip_prefix(&prefix) else {
        let mut s = reader.into_inner();
        let _ = respond(
            &mut s,
            "403 Forbidden",
            "text/plain",
            b"Invalid or expired QR token",
        );
        return Ok(());
    };
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));

    match (method, path) {
        ("GET", "" | "/") => {
            let (pc_name, files, dl_dir) = {
                let st = app.lock().map_err(|_| "state lock")?;
                let list: Vec<(String, u64)> = st
                    .selected_queue
                    .iter()
                    .map(|item| (item.relative_path.as_unix_string(), item.size_bytes))
                    .collect();
                (
                    st.identity.alias().to_owned(),
                    list,
                    st.download_dir.display().to_string(),
                )
            };
            let html = render_page(token, &pc_name, &files, &dl_dir);
            let mut s = reader.into_inner();
            respond(
                &mut s,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            )?;
        }
        ("POST", "/batch-begin") => {
            if hdrs.is_chunked || hdrs.invalid_content_length {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "400 Bad Request",
                    "text/plain",
                    b"Chunked or invalid Content-Length",
                );
                return Ok(());
            }
            let Some(content_len) = hdrs.content_length else {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "411 Length Required",
                    "text/plain",
                    b"Content-Length required",
                );
                return Ok(());
            };
            if content_len == 0 {
                let mut s = reader.into_inner();
                let _ = respond(&mut s, "400 Bad Request", "text/plain", b"Empty manifest");
                return Ok(());
            }
            if content_len > u64::try_from(MAX_BATCH_MANIFEST_BYTES).unwrap_or(u64::MAX) {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "413 Payload Too Large",
                    "text/plain",
                    b"Manifest exceeds 256 KiB limit",
                );
                return Ok(());
            }
            let cap = usize::try_from(content_len).unwrap_or(0);
            let mut body = vec![0u8; cap];
            if reader.read_exact(&mut body).is_err() {
                let mut s = reader.into_inner();
                let _ = respond(&mut s, "400 Bad Request", "text/plain", b"Incomplete body");
                return Ok(());
            }
            let items = match parse_batch_manifest(&body) {
                Ok(v) => v,
                Err(msg) => {
                    let mut s = reader.into_inner();
                    let _ = respond(&mut s, "400 Bad Request", "text/plain", msg.as_bytes());
                    return Ok(());
                }
            };
            let mut total_bytes = 0u64;
            let mut first_rel = String::new();
            for (idx, it) in items.iter().enumerate() {
                let rel = match phone::sanitize_incoming_relative_path(&it.name) {
                    Ok(r) => r,
                    Err(_) => {
                        let mut s = reader.into_inner();
                        let _ = respond(
                            &mut s,
                            "400 Bad Request",
                            "text/plain",
                            b"Invalid relative path in manifest",
                        );
                        return Ok(());
                    }
                };
                if idx == 0 {
                    first_rel = rel.as_unix_string();
                }
                total_bytes = match total_bytes.checked_add(it.size) {
                    Some(sum) => sum,
                    None => {
                        let mut s = reader.into_inner();
                        let _ = respond(
                            &mut s,
                            "400 Bad Request",
                            "text/plain",
                            b"Batch total size overflow",
                        );
                        return Ok(());
                    }
                };
            }
            let (dl_dir, auto_accept, owner, identity) = {
                let st = app.lock().map_err(|_| "state lock")?;
                (
                    st.download_dir.clone(),
                    st.auto_accept_paired,
                    st.hwnd,
                    st.identity.clone(),
                )
            };
            if !auto_accept
                && !confirm(
                    owner,
                    &format!(
                        "Incoming batch from {peer}\n\nSave {} item(s) ({}) to {}?\n\nFirst: {first_rel}",
                        items.len(),
                        format_bytes(total_bytes),
                        dl_dir.display()
                    ),
                )
            {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "403 Forbidden",
                    "text/plain",
                    b"Declined on Windows",
                );
                return Ok(());
            }
            let batch_bytes = identity.random_bytes::<16>().map_err(|e| e.to_string())?;
            let batch_id = phone::hex(&batch_bytes);
            {
                let mut map = batches.lock().map_err(|_| "batch map lock")?;
                map.insert(
                    batch_id.clone(),
                    peer,
                    items.len(),
                    total_bytes,
                    Instant::now(),
                );
            }
            let json = format!("{{\"batch_id\":\"{batch_id}\"}}");
            let mut s = reader.into_inner();
            respond(&mut s, "200 OK", "application/json", json.as_bytes())?;
        }
        ("POST", "/upload") => {
            if hdrs.is_chunked || hdrs.invalid_content_length {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "400 Bad Request",
                    "text/plain",
                    b"Chunked or invalid Content-Length",
                );
                return Ok(());
            }
            let Some(content_len) = hdrs.content_length else {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "411 Length Required",
                    "text/plain",
                    b"Content-Length required",
                );
                return Ok(());
            };
            let raw_name = query_param(query, "name")
                .map(percent_decode_url)
                .unwrap_or_else(|| "browser_upload.bin".to_owned());
            let rel_path = match phone::sanitize_incoming_relative_path(&raw_name) {
                Ok(r) => r,
                Err(_) => {
                    let mut s = reader.into_inner();
                    let _ = respond(&mut s, "400 Bad Request", "text/plain", b"Invalid filename");
                    return Ok(());
                }
            };
            let batch_param = query_param(query, "batch").map(percent_decode_url);
            let (dl_dir, auto_accept, owner, conflict_policy) = {
                let st = app.lock().map_err(|_| "state lock")?;
                (
                    st.download_dir.clone(),
                    st.auto_accept_paired,
                    st.hwnd,
                    st.conflict_policy,
                )
            };
            if let Some(batch_id) = batch_param {
                let allowed = {
                    let mut map = batches.lock().map_err(|_| "batch map lock")?;
                    map.consume_upload(&batch_id, peer, content_len, Instant::now())
                };
                if !allowed {
                    let mut s = reader.into_inner();
                    let _ = respond(
                        &mut s,
                        "403 Forbidden",
                        "text/plain",
                        b"Invalid, expired, or exhausted batch token",
                    );
                    return Ok(());
                }
            } else if !auto_accept
                && !confirm(
                    owner,
                    &format!(
                        "Incoming file from {peer}\n\nSave {} ({}) to {}?",
                        rel_path.as_unix_string(),
                        format_bytes(content_len),
                        dl_dir.display()
                    ),
                )
            {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "403 Forbidden",
                    "text/plain",
                    b"Declined on Windows",
                );
                return Ok(());
            }

            let parent_dir = match phone::ensure_safe_parent_dir(&dl_dir, &rel_path) {
                Ok(p) => p,
                Err(e) => {
                    let mut s = reader.into_inner();
                    let _ = respond(&mut s, "403 Forbidden", "text/plain", e.message.as_bytes());
                    return Ok(());
                }
            };
            let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
            let temp = parent_dir.join(format!(
                ".rustlink-web-{}-{}-{seq}.part",
                std::process::id(),
                now_unix_ms()
            ));
            let out_file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            let _ = out_file.set_len(content_len);
            let mut out = std::io::BufWriter::with_capacity(IO_BUF_BYTES, out_file);
            let mut remaining = content_len;
            let mut buf = vec![0u8; IO_BUF_BYTES];
            let mut received = 0u64;
            let mut last_ui = Instant::now();
            let display_rel = rel_path.as_unix_string();
            while remaining > 0 {
                let want = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
                let n = reader.read(&mut buf[..want])?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
                let n_u64 = u64::try_from(n).unwrap_or(0);
                remaining = remaining.saturating_sub(n_u64);
                received = received.saturating_add(n_u64);
                if last_ui.elapsed() >= Duration::from_millis(120) {
                    last_ui = Instant::now();
                    set_progress(
                        app,
                        received,
                        content_len,
                        &format!("Receiving {display_rel}"),
                    );
                }
            }
            let out_file = out.into_inner()?;
            out_file.sync_all()?;
            drop(out_file);
            let mut s = reader.into_inner();
            if remaining != 0 {
                let _ = std::fs::remove_file(&temp);
                set_progress(app, 0, 0, "");
                let _ = respond(
                    &mut s,
                    "400 Bad Request",
                    "text/plain",
                    b"Incomplete upload",
                );
                return Ok(());
            }
            let saved = match phone::publish_at(&temp, &dl_dir, &rel_path, conflict_policy) {
                Ok(p) => p,
                Err(e) => {
                    let _ = std::fs::remove_file(&temp);
                    set_progress(app, 0, 0, "");
                    let _ = respond(&mut s, "403 Forbidden", "text/plain", e.message.as_bytes());
                    return Ok(());
                }
            };
            if let Ok(mut st) = app.lock() {
                st.progress_done = 0;
                st.progress_total = 0;
                st.progress_label.clear();
                st.last_completed_folder = Some(dl_dir);
            }
            append_log(
                app,
                LogLevel::Info,
                "share",
                &format!(
                    "Saved {} ({})",
                    saved.file_name().unwrap_or_default().to_string_lossy(),
                    format_bytes(received)
                ),
            );
            respond(&mut s, "200 OK", "text/plain", b"Saved")?;
        }
        ("GET", "/download") => {
            let idx = query_param(query, "i")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let sel = app
                .lock()
                .ok()
                .and_then(|st| st.selected_queue.get(idx).cloned());
            let mut s = reader.into_inner();
            let Some(item) = sel else {
                let _ = respond(&mut s, "404 Not Found", "text/plain", b"File not found");
                return Ok(());
            };
            let fname = item
                .relative_path
                .file_name()
                .unwrap_or("file.bin")
                .replace(['"', '\r', '\n'], "_");
            let mut f = File::open(&item.disk_path)?;
            let len = f.metadata()?.len();
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"{fname}\"\r\nContent-Length: {len}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
            );
            s.write_all(hdr.as_bytes())?;
            let mut dl_buf = vec![0u8; IO_BUF_BYTES];
            loop {
                let n = f.read(&mut dl_buf)?;
                if n == 0 {
                    break;
                }
                s.write_all(&dl_buf[..n])?;
            }
            s.flush()?;
            append_log(
                app,
                LogLevel::Info,
                "share",
                &format!("Sent '{fname}' to {peer}"),
            );
        }
        ("GET", "/download-all") => {
            let queue = app
                .lock()
                .ok()
                .map(|st| st.selected_queue.clone())
                .unwrap_or_default();
            let mut s = reader.into_inner();
            if queue.is_empty() {
                let _ = respond(
                    &mut s,
                    "404 Not Found",
                    "text/plain",
                    b"No files selected on Windows",
                );
                return Ok(());
            }
            let hdr = concat!(
                "HTTP/1.1 200 OK\r\n",
                "Content-Type: application/zip\r\n",
                "Content-Disposition: attachment; filename=\"rustlink-batch.zip\"\r\n",
                "Transfer-Encoding: chunked\r\n",
                "Cache-Control: no-store\r\n",
                "X-Content-Type-Options: nosniff\r\n",
                "Connection: close\r\n\r\n"
            );
            s.write_all(hdr.as_bytes())?;
            let streamed = zip_stream::stream_zip_chunked(&mut s, &queue)?;
            append_log(
                app,
                LogLevel::Info,
                "share",
                &format!(
                    "Sent {} item(s) as rustlink-batch.zip ({}) to {peer}",
                    queue.len(),
                    format_bytes(streamed)
                ),
            );
        }
        ("GET", "/clip") => {
            let mut s = reader.into_inner();
            match WindowsClipboard.read_current() {
                Ok(Some(ClipboardPayload::Text(t))) => {
                    respond(&mut s, "200 OK", "text/plain; charset=utf-8", t.as_bytes())?;
                }
                _ => {
                    respond(&mut s, "404 Not Found", "text/plain", b"")?;
                }
            }
        }
        ("POST", "/clip") => {
            if hdrs.is_chunked || hdrs.invalid_content_length {
                let mut s = reader.into_inner();
                let _ = respond(&mut s, "400 Bad Request", "text/plain", b"Invalid length");
                return Ok(());
            }
            let Some(content_len) = hdrs.content_length else {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "411 Length Required",
                    "text/plain",
                    b"Content-Length required",
                );
                return Ok(());
            };
            if content_len > u64::try_from(IO_BUF_BYTES).unwrap_or(u64::MAX) {
                let mut s = reader.into_inner();
                let _ = respond(
                    &mut s,
                    "413 Payload Too Large",
                    "text/plain",
                    b"Clipboard exceeds 1 MiB",
                );
                return Ok(());
            }
            let cap = usize::try_from(content_len).unwrap_or(0);
            let mut body = vec![0u8; cap];
            reader.read_exact(&mut body)?;
            let text = String::from_utf8_lossy(&body).into_owned();
            let (auto_accept, owner) = {
                let st = app.lock().map_err(|_| "state lock")?;
                (st.auto_accept_paired, st.hwnd)
            };
            let mut s = reader.into_inner();
            if !auto_accept && !confirm(owner, &format!("Replace clipboard with text from {peer}?"))
            {
                let _ = respond(
                    &mut s,
                    "403 Forbidden",
                    "text/plain",
                    b"Declined on Windows",
                );
                return Ok(());
            }
            let _ = WindowsClipboard.write_current(&ClipboardPayload::Text(text));
            append_log(
                app,
                LogLevel::Info,
                "share",
                &format!("Clipboard received from {peer}"),
            );
            respond(&mut s, "200 OK", "text/plain", b"Copied to PC clipboard")?;
        }
        _ => {
            let mut s = reader.into_inner();
            let _ = respond(&mut s, "404 Not Found", "text/plain", b"Not Found");
        }
    }
    Ok(())
}

fn percent_decode_url(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i.saturating_add(2) < bytes.len() {
            let hi = bytes
                .get(i.saturating_add(1))
                .and_then(|&b| char::from(b).to_digit(16));
            let lo = bytes
                .get(i.saturating_add(2))
                .and_then(|&b| char::from(b).to_digit(16));
            if let (Some(h), Some(l)) = (hi, lo) {
                let combined = h.saturating_mul(16).saturating_add(l);
                if let Ok(byte) = u8::try_from(combined) {
                    out.push(byte);
                }
                i = i.saturating_add(3);
                continue;
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i = i.saturating_add(1);
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn make_test_shared_app(
        dl_dir: PathBuf,
        auto_accept: bool,
    ) -> std::io::Result<Arc<Mutex<SharedApp>>> {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let id = Arc::new(
            DeviceIdentity::generate("TestPC").map_err(|e| std::io::Error::other(e.to_string()))?,
        );
        let local_id = id.local_device_id();
        Ok(Arc::new(Mutex::new(SharedApp {
            rt,
            identity: id,
            download_dir: dl_dir,
            selected_queue: Vec::new(),
            selected_files: Vec::new(),
            approved_batches: Arc::new(ApprovedBatches::new()),
            active_cancel: None,
            batch_active: false,
            queue_scroll: 0,
            last_failed_batch: None,
            last_completed_folder: None,
            conflict_policy: ConflictPolicy::KeepBoth,
            auto_accept_paired: auto_accept,
            dark_mode: true,
            show_settings: false,
            active_tab: NavTab::Home,
            status_line: String::new(),
            pin: "000000".to_owned(),
            phone_port: phone::DEFAULT_PHONE_PORT,
            pc_port: DEFAULT_TRANSFER_PORT,
            qr_uri_app: String::new(),
            qr_w: 0,
            qr_h: 0,
            qr_bgra: Vec::new(),
            web_share: None,
            progress_done: 0,
            progress_total: 0,
            progress_label: String::new(),
            peers: Vec::new(),
            diagnostics: DiagnosticBuffer::new(32),
            clipboard_engine: ClipboardSyncEngine::new(local_id, ClipboardConfig::default()),
            trust: TrustStore::new(),
            stripes: Arc::new(StripeCoordinator::new()),
            hwnd: 0,
            radar_phase: 0,
            hover_idx: None,
            zones: Vec::new(),
            scanning: false,
        })))
    }

    fn run_one_http<F>(
        app: &Arc<Mutex<SharedApp>>,
        token: &str,
        batches: &Arc<Mutex<WebBatchMap>>,
        raw_request: &[u8],
        confirm: F,
    ) -> std::io::Result<Vec<u8>>
    where
        F: FnMut(usize, &str) -> bool + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let req = raw_request.to_vec();
        let client_handle = thread::spawn(move || -> std::io::Result<Vec<u8>> {
            let mut client = TcpStream::connect(addr)?;
            client.write_all(&req)?;
            client.flush()?;
            let _ = client.shutdown(std::net::Shutdown::Write);
            let mut resp = Vec::new();
            client.read_to_end(&mut resp)?;
            Ok(resp)
        });
        let (server_stream, _) = listener.accept()?;
        let _ = handle_http(server_stream, token, app, batches, confirm);
        client_handle
            .join()
            .map_err(|_| std::io::Error::other("client thread panicked"))?
    }

    fn status_line(resp: &[u8]) -> String {
        let s = String::from_utf8_lossy(resp);
        s.lines().next().unwrap_or("").trim().to_owned()
    }

    fn body_str(resp: &[u8]) -> String {
        let s = String::from_utf8_lossy(resp);
        s.split_once("\r\n\r\n")
            .map(|(_, b)| b.to_owned())
            .unwrap_or_default()
    }

    #[test]
    fn rendered_html_has_zero_external_urls_and_includes_batch_controls() {
        let html = render_page(
            "0123456789abcdef0123456789abcdef",
            "MyPC",
            &[("Folder/a.txt".to_owned(), 123)],
            "C:\\Users\\Test\\Downloads",
        );
        let lower = html.to_ascii_lowercase();
        assert!(!lower.contains("http://"));
        assert!(!lower.contains("https://"));
        assert!(!lower.contains("//cdn"));
        assert!(!lower.contains("fonts.googleapis"));
        assert!(html.contains("/download-all"));
        assert!(html.contains("Download All (.zip)"));
        assert!(html.contains("webkitdirectory"));
        assert!(html.contains("webkitGetAsEntry"));
        assert!(html.contains("batch-begin"));
        assert!(html.contains("Cancel"));
        assert!(html.contains("Retry Failed"));
        assert!(html.contains("Folder/a.txt"));
    }

    #[test]
    fn batch_begin_and_upload_single_approval_and_strict_enforcement() -> std::io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("rustlink-webshare-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let app = make_test_shared_app(root.clone(), false)?;
        let batches = Arc::new(Mutex::new(WebBatchMap::default()));
        let tok = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let approvals = Arc::new(AtomicUsize::new(0));

        // 1. batch-begin with 2 nested items -> single approval prompt, returns 200 JSON batch_id
        let manifest = r#"{"items":[{"name":"Trip/day1.txt","size":5},{"name":"Trip/sub/photo.bin","size":4}]}"#;
        let req1 = format!(
            "POST /{tok}/batch-begin HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{manifest}",
            manifest.len()
        );
        let app_c = approvals.clone();
        let resp1 = run_one_http(&app, tok, &batches, req1.as_bytes(), move |_, _| {
            app_c.fetch_add(1, Ordering::SeqCst);
            true
        })?;
        assert_eq!(status_line(&resp1), "HTTP/1.1 200 OK");
        assert_eq!(approvals.load(Ordering::SeqCst), 1);
        let b1 = body_str(&resp1);
        let batch_id = b1
            .split("\"batch_id\":\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or("")
            .to_owned();
        assert_eq!(batch_id.len(), 32);

        // 2. Upload both items under batch_id -> confirm callback must NOT be invoked again
        for (name, payload) in [("Trip/day1.txt", "hello"), ("Trip/sub/photo.bin", "1234")] {
            let req_u = format!(
                "POST /{tok}/upload?batch={batch_id}&name={name} HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{payload}",
                payload.len()
            );
            let app_c = approvals.clone();
            let resp_u = run_one_http(&app, tok, &batches, req_u.as_bytes(), move |_, _| {
                app_c.fetch_add(1, Ordering::SeqCst);
                true
            })?;
            assert_eq!(status_line(&resp_u), "HTTP/1.1 200 OK");
        }
        assert_eq!(approvals.load(Ordering::SeqCst), 1);
        assert_eq!(std::fs::read(root.join("Trip").join("day1.txt"))?, b"hello");
        assert_eq!(
            std::fs::read(root.join("Trip").join("sub").join("photo.bin"))?,
            b"1234"
        );

        // 3. Exhausted batch token -> 403 Forbidden (never falls back to unbatched approval)
        let req_exhausted = format!(
            "POST /{tok}/upload?batch={batch_id}&name=extra.txt HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1\r\n\r\nx"
        );
        let app_c = approvals.clone();
        let resp_ex = run_one_http(
            &app,
            tok,
            &batches,
            req_exhausted.as_bytes(),
            move |_, _| {
                app_c.fetch_add(1, Ordering::SeqCst);
                true
            },
        )?;
        assert_eq!(status_line(&resp_ex), "HTTP/1.1 403 Forbidden");
        assert_eq!(approvals.load(Ordering::SeqCst), 1);

        // 4. Unknown batch token -> 403 Forbidden
        let req_unk = format!(
            "POST /{tok}/upload?batch=ffffffffffffffffffffffffffffffff&name=x.txt HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1\r\n\r\nx"
        );
        let resp_unk = run_one_http(&app, tok, &batches, req_unk.as_bytes(), |_, _| true)?;
        assert_eq!(status_line(&resp_unk), "HTTP/1.1 403 Forbidden");

        // 5. Cross-IP, expired, and over-quota batch tokens -> 403 Forbidden
        if let Ok(mut map) = batches.lock() {
            map.insert(
                "11111111111111111111111111111111".to_owned(),
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 99)),
                1,
                100,
                Instant::now(),
            );
            if let Some(expired_at) = Instant::now().checked_sub(Duration::from_secs(1)) {
                map.entries.insert(
                    "22222222222222222222222222222222".to_owned(),
                    WebBatchEntry {
                        peer_ip: IpAddr::V4(Ipv4Addr::LOCALHOST),
                        remaining_items: 1,
                        remaining_bytes: 100,
                        expires_at: expired_at,
                    },
                );
            }
            map.insert(
                "33333333333333333333333333333333".to_owned(),
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                1,
                3,
                Instant::now(),
            );
        }
        for (bad_id, sz) in [
            ("11111111111111111111111111111111", 1usize),
            ("22222222222222222222222222222222", 1usize),
            ("33333333333333333333333333333333", 4usize),
        ] {
            let body = "a".repeat(sz);
            let req_b = format!(
                "POST /{tok}/upload?batch={bad_id}&name=a.txt HTTP/1.1\r\nHost: localhost\r\nContent-Length: {sz}\r\n\r\n{body}"
            );
            let resp_b = run_one_http(&app, tok, &batches, req_b.as_bytes(), |_, _| true)?;
            assert_eq!(status_line(&resp_b), "HTTP/1.1 403 Forbidden");
        }

        // 6. Missing Content-Length -> 411 Length Required; Transfer-Encoding: chunked -> 400 Bad Request
        let req_411 = format!("POST /{tok}/upload?name=a.txt HTTP/1.1\r\nHost: localhost\r\n\r\n");
        let resp_411 = run_one_http(&app, tok, &batches, req_411.as_bytes(), |_, _| true)?;
        assert_eq!(status_line(&resp_411), "HTTP/1.1 411 Length Required");

        let req_chunked = format!(
            "POST /{tok}/upload?name=a.txt HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n"
        );
        let resp_chunked = run_one_http(&app, tok, &batches, req_chunked.as_bytes(), |_, _| true)?;
        assert_eq!(status_line(&resp_chunked), "HTTP/1.1 400 Bad Request");

        // 7. Traversal path rejection in both batch-begin and /upload
        let evil_manifest = r#"{"items":[{"name":"../evil.txt","size":4}]}"#;
        let req_evil_m = format!(
            "POST /{tok}/batch-begin HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{evil_manifest}",
            evil_manifest.len()
        );
        let resp_evil_m = run_one_http(&app, tok, &batches, req_evil_m.as_bytes(), |_, _| true)?;
        assert_eq!(status_line(&resp_evil_m), "HTTP/1.1 400 Bad Request");

        let req_evil_u = format!(
            "POST /{tok}/upload?name=..%2Fevil.txt HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\n\r\nevil"
        );
        let resp_evil_u = run_one_http(&app, tok, &batches, req_evil_u.as_bytes(), |_, _| true)?;
        assert_eq!(status_line(&resp_evil_u), "HTTP/1.1 400 Bad Request");

        // 8. Manifest > 256 KiB -> 413 Payload Too Large
        let req_413 = format!(
            "POST /{tok}/batch-begin HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n",
            MAX_BATCH_MANIFEST_BYTES.saturating_add(1)
        );
        let resp_413 = run_one_http(&app, tok, &batches, req_413.as_bytes(), |_, _| true)?;
        assert_eq!(status_line(&resp_413), "HTTP/1.1 413 Payload Too Large");

        // 9. GET /download-all returns HTTP 200 chunked ZIP
        let sample_file = root.join("Trip").join("day1.txt");
        if let Ok(mut st) = app.lock() {
            let rel = SafeRelativePath::parse("Trip/day1.txt")
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e.message))?;
            st.selected_queue.push(BatchSourceItem {
                disk_path: sample_file,
                relative_path: rel,
                size_bytes: 5,
            });
        }
        let req_dl = format!("GET /{tok}/download-all HTTP/1.1\r\nHost: localhost\r\n\r\n");
        let resp_dl = run_one_http(&app, tok, &batches, req_dl.as_bytes(), |_, _| false)?;
        assert_eq!(status_line(&resp_dl), "HTTP/1.1 200 OK");
        let hdr_str = String::from_utf8_lossy(&resp_dl);
        assert!(hdr_str.contains("Content-Type: application/zip"));
        assert!(hdr_str.contains("Transfer-Encoding: chunked"));

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
