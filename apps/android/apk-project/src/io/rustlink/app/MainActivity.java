package io.rustlink.app;

import android.app.*;
import android.content.*;
import android.database.Cursor;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.os.Environment;
import android.provider.DocumentsContract;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.text.TextUtils;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;

/**
 * RustLink Android — Offline Quick Share-inspired client (v0.6.0).
 * Supports Wi-Fi discovery (UDP RLD1?), QR/link/PIN pairing, additive multi-file & nested folder
 * queue (RLP3 op=11 / op=13), aggregate + per-item progress, cancel/retry, and 1-tap clipboard sync.
 */
public final class MainActivity extends Activity {
    private static final int BG = 0xff0b1220, CARD = 0xff141e30, CARD_ALT = 0xff1d2b42;
    private static final int ACCENT = 0xff38bdf8, ACCENT_DARK = 0xff072434, MINT = 0xff34d399;
    private static final int DANGER = 0xffef4444, WARN = 0xfff59e0b;
    private static final int WHITE = 0xfff5f9ff, MUTED = 0xff94a3b8;
    private static final int REQ_FILES = 7, REQ_FOLDER = 8;
    private static final int MAX_VISIBLE_QUEUE_ROWS = 30;
    private static final String PREFS = "rustlink_pair_v1", KEY_IP = "pc_ip", KEY_CODE = "pc_code", KEY_NAME = "pc_name";

    private static final class QueueItem {
        final Uri uri;
        final String relPath;
        final long sizeBytes;

        QueueItem(Uri uri, String relPath, long sizeBytes) {
            this.uri = uri;
            this.relPath = relPath;
            this.sizeBytes = sizeBytes;
        }
    }

    private LinearLayout root, pairingView, shareView, manualBox, nearbyList, queueList, xferActionRow;
    private EditText ip, code, text;
    private TextView status, heroSub, selText, selHint, peerTitle, peerSub;
    private Button sendFilesBtn, clearQueueBtn, cancelBtn, retryBtn;
    private ProgressBar progressBar;
    private ScrollView scroll;
    private boolean paired, busy;
    private int retryOp; // 0 = none, 11 = retry send, 13 = retry receive
    private final List<QueueItem> files = new ArrayList<>();
    private final List<Button> allButtons = new ArrayList<>();
    private final AtomicBoolean cancelFlag = new AtomicBoolean(false);
    private final AtomicReference<RustLinkEngine> activeEngine = new AtomicReference<>();
    private final AtomicInteger scanGen = new AtomicInteger(0);
    private long tick;

    private int dp(int n) { return Math.round(n * getResources().getDisplayMetrics().density); }

    private GradientDrawable pill(int color, int radiusDp, int strokeColor, int strokeDp) {
        GradientDrawable d = new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radiusDp));
        if (strokeDp > 0) d.setStroke(dp(strokeDp), strokeColor);
        return d;
    }

    private TextView tv(LinearLayout parent, String s, int sp, int color, boolean bold) {
        TextView v = new TextView(this);
        v.setText(s);
        v.setTextSize(sp);
        v.setTextColor(color);
        if (bold) v.setTypeface(Typeface.DEFAULT_BOLD);
        parent.addView(v);
        return v;
    }

    private LinearLayout card(LinearLayout parent, int bg, int radiusDp) {
        LinearLayout c = new LinearLayout(this);
        c.setOrientation(LinearLayout.VERTICAL);
        c.setBackground(pill(bg, radiusDp, 0xff2a3c58, 1));
        c.setPadding(dp(16), dp(16), dp(16), dp(16));
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2);
        p.topMargin = dp(12);
        parent.addView(c, p);
        return c;
    }

    private Button roundedBtn(LinearLayout row, String label, int bg, int fg, Runnable action, boolean flex) {
        return roundedBtn(row, label, bg, fg, action, flex, true);
    }

    private Button roundedBtn(LinearLayout row, String label, int bg, int fg, Runnable action, boolean flex, boolean trackBusy) {
        Button b = new Button(this);
        b.setText(label);
        b.setAllCaps(false);
        b.setTextSize(14);
        b.setTypeface(Typeface.DEFAULT_BOLD);
        b.setTextColor(fg);
        b.setBackground(pill(bg, 26, 0, 0));
        b.setMinHeight(dp(48));
        b.setPadding(dp(14), dp(10), dp(14), dp(10));
        b.setOnClickListener(v -> action.run());
        LinearLayout.LayoutParams p = flex
                ? new LinearLayout.LayoutParams(0, -2, 1f)
                : new LinearLayout.LayoutParams(-1, -2);
        p.topMargin = dp(8);
        if (flex && row.getChildCount() > 0) p.leftMargin = dp(8);
        row.addView(b, p);
        if (trackBusy) allButtons.add(b);
        return b;
    }

    private EditText input(LinearLayout parent, String hint) {
        EditText e = new EditText(this);
        e.setSingleLine();
        e.setHint(hint);
        e.setTextColor(WHITE);
        e.setHintTextColor(MUTED);
        e.setTextSize(15);
        e.setBackground(pill(BG, 14, 0xff2a3c58, 1));
        e.setPadding(dp(14), dp(12), dp(14), dp(12));
        e.setSaveEnabled(false);
        LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(-1, -2);
        p.topMargin = dp(8);
        parent.addView(e, p);
        return e;
    }

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        scroll = new ScrollView(this);
        scroll.setBackgroundColor(BG);
        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setPadding(dp(18), dp(28), dp(18), dp(32));
        scroll.addView(root);
        setContentView(scroll);

        // Quick Share Header
        LinearLayout top = new LinearLayout(this);
        top.setGravity(Gravity.CENTER_VERTICAL);
        TextView badge = new TextView(this);
        badge.setText("RL");
        badge.setTextSize(14);
        badge.setTypeface(Typeface.DEFAULT_BOLD);
        badge.setTextColor(ACCENT_DARK);
        badge.setGravity(Gravity.CENTER);
        badge.setBackground(pill(ACCENT, 22, 0, 0));
        top.addView(badge, new LinearLayout.LayoutParams(dp(40), dp(40)));
        LinearLayout titles = new LinearLayout(this);
        titles.setOrientation(LinearLayout.VERTICAL);
        titles.setPadding(dp(12), 0, 0, 0);
        tv(titles, "RustLink", 22, WHITE, true);
        heroSub = tv(titles, "Quick offline sharing on Wi-Fi", 12, MINT, false);
        top.addView(titles);
        root.addView(top);

        status = tv(root, "Ready to share", 13, MUTED, false);
        status.setPadding(dp(2), dp(10), dp(2), dp(4));
        progressBar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progressBar.setMax(100);
        progressBar.setVisibility(View.GONE);
        root.addView(progressBar);

        xferActionRow = new LinearLayout(this);
        root.addView(xferActionRow);
        cancelBtn = roundedBtn(xferActionRow, "Cancel Transfer", DANGER, WHITE, this::cancelTransfer, true, false);
        cancelBtn.setVisibility(View.GONE);
        retryBtn = roundedBtn(xferActionRow, "Retry", WARN, ACCENT_DARK, this::retryLastTransfer, true, true);
        retryBtn.setVisibility(View.GONE);

        // === PAIRING VIEW (Nearby Radar + Paste Link + Manual) ===
        pairingView = new LinearLayout(this);
        pairingView.setOrientation(LinearLayout.VERTICAL);
        root.addView(pairingView);

        LinearLayout radarCard = card(pairingView, CARD, 22);
        tv(radarCard, "Nearby Windows PCs", 17, WHITE, true);
        tv(radarCard, "Keep PC and phone on the same Wi-Fi or hotspot.", 13, MUTED, false);
        nearbyList = new LinearLayout(this);
        nearbyList.setOrientation(LinearLayout.VERTICAL);
        radarCard.addView(nearbyList);
        roundedBtn(radarCard, "Find PC on Wi-Fi", ACCENT, ACCENT_DARK, this::discoverWindows, false);

        LinearLayout qrCard = card(pairingView, CARD, 22);
        tv(qrCard, "Connect instantly", 17, WHITE, true);
        tv(qrCard, "Click Copy Link on Windows, then tap Paste Link below — or scan the QR code with your camera.", 13, MUTED, false);
        LinearLayout qRow = new LinearLayout(this);
        qrCard.addView(qRow);
        roundedBtn(qRow, "Paste Link", MINT, ACCENT_DARK, this::pastePairingLink, true);
        roundedBtn(qRow, "Enter Code", CARD_ALT, WHITE, () -> {
            manualBox.setVisibility(View.VISIBLE);
            ip.requestFocus();
            scroll.post(() -> scroll.fullScroll(View.FOCUS_DOWN));
        }, true);

        manualBox = card(pairingView, CARD, 22);
        tv(manualBox, "Manual Pairing", 16, WHITE, true);
        ip = input(manualBox, "PC address (e.g. 192.168.31.182)");
        ip.setKeyListener(android.text.method.DigitsKeyListener.getInstance("0123456789.,:"));
        code = input(manualBox, "32-character code from Windows");
        code.setTypeface(Typeface.MONOSPACE);
        roundedBtn(manualBox, "Connect", ACCENT, ACCENT_DARK, this::connect, false);
        manualBox.setVisibility(View.GONE);

        // === CONNECTED QUICK SHARE VIEW ===
        shareView = new LinearLayout(this);
        shareView.setOrientation(LinearLayout.VERTICAL);
        root.addView(shareView);

        // Connected PC pill card
        LinearLayout pcCard = card(shareView, CARD, 22);
        LinearLayout pcRow = new LinearLayout(this);
        pcRow.setGravity(Gravity.CENTER_VERTICAL);
        TextView pcAvatar = new TextView(this);
        pcAvatar.setText("PC");
        pcAvatar.setTextSize(15);
        pcAvatar.setTypeface(Typeface.DEFAULT_BOLD);
        pcAvatar.setTextColor(ACCENT_DARK);
        pcAvatar.setGravity(Gravity.CENTER);
        pcAvatar.setBackground(pill(MINT, 24, 0, 0));
        pcRow.addView(pcAvatar, new LinearLayout.LayoutParams(dp(46), dp(46)));
        LinearLayout pcInfo = new LinearLayout(this);
        pcInfo.setOrientation(LinearLayout.VERTICAL);
        pcInfo.setPadding(dp(12), 0, 0, 0);
        peerTitle = tv(pcInfo, "Windows PC", 17, WHITE, true);
        peerSub = tv(pcInfo, "Ready • Encrypted TLS 1.3", 12, MINT, false);
        pcRow.addView(pcInfo, new LinearLayout.LayoutParams(0, -2, 1f));
        Button forgetBtn = new Button(this);
        forgetBtn.setText("Switch");
        forgetBtn.setAllCaps(false);
        forgetBtn.setTextColor(WHITE);
        forgetBtn.setTextSize(12);
        forgetBtn.setBackground(pill(CARD_ALT, 18, 0, 0));
        forgetBtn.setOnClickListener(v -> {
            if (busy) return;
            clearPairing();
            ip.setText("");
            code.setText("");
            showPaired(false);
            discoverWindows();
        });
        pcRow.addView(forgetBtn);
        pcCard.addView(pcRow);

        // Hero File & Folder Queue Card
        LinearLayout dropCard = new LinearLayout(this);
        dropCard.setOrientation(LinearLayout.VERTICAL);
        dropCard.setBackground(pill(0xff0f2438, 22, ACCENT, 2));
        dropCard.setPadding(dp(16), dp(18), dp(16), dp(18));
        LinearLayout.LayoutParams dpParams = new LinearLayout.LayoutParams(-1, -2);
        dpParams.topMargin = dp(12);
        shareView.addView(dropCard, dpParams);

        selText = tv(dropCard, "Add files or a folder to send", 16, WHITE, true);
        selText.setGravity(Gravity.CENTER);
        selHint = tv(dropCard, "Direct Wi-Fi transfer • Single approval per batch", 12, MUTED, false);
        selHint.setGravity(Gravity.CENTER);
        selHint.setPadding(0, dp(2), 0, dp(6));

        LinearLayout pickRow = new LinearLayout(this);
        dropCard.addView(pickRow);
        roundedBtn(pickRow, "Add Files", CARD_ALT, WHITE, this::pickFiles, true);
        roundedBtn(pickRow, "Add Folder", CARD_ALT, WHITE, this::pickFolder, true);

        queueList = new LinearLayout(this);
        queueList.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams qlp = new LinearLayout.LayoutParams(-1, -2);
        qlp.topMargin = dp(8);
        dropCard.addView(queueList, qlp);

        LinearLayout sendRow = new LinearLayout(this);
        dropCard.addView(sendRow);
        sendFilesBtn = roundedBtn(sendRow, "Send Batch to PC", MINT, ACCENT_DARK, () -> runTransfer(11), true);
        clearQueueBtn = roundedBtn(sendRow, "Clear", CARD_ALT, WHITE, () -> {
            if (busy) return;
            files.clear();
            if (retryOp == 11) retryOp = 0;
            updateSelectionUi();
            notice("Queue cleared");
        }, false);
        clearQueueBtn.setLayoutParams(new LinearLayout.LayoutParams(-2, -2));
        ((LinearLayout.LayoutParams) clearQueueBtn.getLayoutParams()).topMargin = dp(8);
        ((LinearLayout.LayoutParams) clearQueueBtn.getLayoutParams()).leftMargin = dp(8);
        sendFilesBtn.setVisibility(View.GONE);
        clearQueueBtn.setVisibility(View.GONE);

        // 2-Tile Receive Row
        LinearLayout recvRow = new LinearLayout(this);
        LinearLayout.LayoutParams rr = new LinearLayout.LayoutParams(-1, -2);
        rr.topMargin = dp(4);
        shareView.addView(recvRow, rr);
        roundedBtn(recvRow, "Receive from PC", ACCENT, ACCENT_DARK, () -> runTransfer(13), true);
        roundedBtn(recvRow, "Downloads", CARD, WHITE, () -> {
            try { startActivity(new Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS)); }
            catch (Exception e) { notice("Open Files app -> Downloads/RustLink"); }
        }, true);

        // Quick Clipboard Card
        LinearLayout clipCard = card(shareView, CARD, 22);
        tv(clipCard, "Clipboard", 15, WHITE, true);
        text = input(clipCard, "Paste text or link…");
        LinearLayout cRow = new LinearLayout(this);
        clipCard.addView(cRow);
        roundedBtn(cRow, "Send Text", ACCENT, ACCENT_DARK, () -> runTransfer(2), true);
        roundedBtn(cRow, "Get PC Text", CARD_ALT, WHITE, () -> runTransfer(4), true);
        roundedBtn(clipCard, "Copy Text to Phone", CARD_ALT, WHITE, () -> {
            String v = text.getText().toString();
            if (v.isEmpty()) { notice("No text to copy"); return; }
            getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("RustLink", v));
            notice("Copied to phone ✓");
        }, false);

        SharedPreferences prefs = getSharedPreferences(PREFS, MODE_PRIVATE);
        String savedIp = prefs.getString(KEY_IP, "");
        String savedCode = prefs.getString(KEY_CODE, "");
        String savedName = prefs.getString(KEY_NAME, "Windows PC");
        if (!savedIp.isEmpty() && savedCode.matches("[0-9a-f]{32}")) {
            ip.setText(savedIp);
            code.setText(savedCode);
            peerTitle.setText(savedName);
            peerSub.setText(savedIp + " • TLS 1.3");
            showPaired(true);
        } else {
            showPaired(false);
            discoverWindows();
        }
        accept(getIntent());
    }

    private void discoverWindows() {
        int gen = scanGen.incrementAndGet();
        nearbyList.removeAllViews();
        TextView searching = tv(nearbyList, "Scanning Wi-Fi…", 13, MUTED, false);
        searching.setPadding(0, dp(8), 0, dp(4));
        new Thread(() -> {
            List<String[]> found = new ArrayList<>();
            try (DatagramSocket sock = new DatagramSocket()) {
                sock.setBroadcast(true);
                sock.setSoTimeout(1600);
                byte[] probe = "RLD1?".getBytes(StandardCharsets.UTF_8);
                try {
                    sock.send(new DatagramPacket(probe, probe.length, InetAddress.getByName("255.255.255.255"), 45318));
                    sock.send(new DatagramPacket(probe, probe.length, InetAddress.getByName("239.255.77.77"), 45318));
                } catch (IOException ignored) {}
                byte[] buf = new byte[512];
                long end = System.currentTimeMillis() + 1800;
                while (System.currentTimeMillis() < end) {
                    try {
                        DatagramPacket pkt = new DatagramPacket(buf, buf.length);
                        sock.receive(pkt);
                        String body = new String(pkt.getData(), 0, pkt.getLength(), StandardCharsets.UTF_8);
                        String name = extractJson(body, "name");
                        String host = extractJson(body, "ip");
                        String port = extractJson(body, "port");
                        if (host.isEmpty()) host = pkt.getAddress().getHostAddress();
                        String addr = port.isEmpty() || "45319".equals(port) ? host : (host + ":" + port);
                        boolean dup = false;
                        for (String[] f : found) if (f[1].equals(addr)) dup = true;
                        if (!dup) found.add(new String[]{name.isEmpty() ? "Windows PC" : name, addr});
                    } catch (IOException e) { break; }
                }
            } catch (Exception ignored) {}

            runOnUiThread(() -> {
                if (gen != scanGen.get()) return;
                nearbyList.removeAllViews();
                if (found.isEmpty()) {
                    tv(nearbyList, "No PC answered yet. Check same Wi-Fi/hotspot, tap Paste Link, or scan the Windows QR.", 12, MUTED, false)
                            .setPadding(0, dp(8), 0, dp(4));
                    return;
                }
                for (String[] pc : found) {
                    LinearLayout tile = new LinearLayout(this);
                    tile.setGravity(Gravity.CENTER_VERTICAL);
                    tile.setBackground(pill(CARD_ALT, 16, 0xff2a3c58, 1));
                    tile.setPadding(dp(12), dp(10), dp(12), dp(10));
                    LinearLayout.LayoutParams tp = new LinearLayout.LayoutParams(-1, -2);
                    tp.topMargin = dp(8);
                    TextView av = new TextView(this);
                    av.setText("PC");
                    av.setTextSize(13);
                    av.setTypeface(Typeface.DEFAULT_BOLD);
                    av.setTextColor(ACCENT_DARK);
                    av.setGravity(Gravity.CENTER);
                    av.setBackground(pill(ACCENT, 20, 0, 0));
                    tile.addView(av, new LinearLayout.LayoutParams(dp(38), dp(38)));
                    LinearLayout info = new LinearLayout(this);
                    info.setOrientation(LinearLayout.VERTICAL);
                    info.setPadding(dp(12), 0, 0, 0);
                    tv(info, pc[0], 15, WHITE, true);
                    tv(info, pc[1] + " • Tap to fill address", 12, MINT, false);
                    tile.addView(info);
                    tile.setOnClickListener(v -> {
                        ip.setText(pc[1]);
                        peerTitle.setText(pc[0]);
                        manualBox.setVisibility(View.VISIBLE);
                        code.requestFocus();
                        notice("Selected " + pc[0] + " — paste/enter pairing code");
                    });
                    nearbyList.addView(tile, tp);
                }
            });
        }, "rl-radar").start();
    }

    private static String extractJson(String json, String key) {
        String marker = "\"" + key + "\":";
        int i = json.indexOf(marker);
        if (i < 0) return "";
        i += marker.length();
        while (i < json.length() && json.charAt(i) == ' ') i++;
        if (i < json.length() && json.charAt(i) == '"') {
            int j = json.indexOf('"', i + 1);
            return j > i ? json.substring(i + 1, j) : "";
        }
        int j = i;
        while (j < json.length() && Character.isDigit(json.charAt(j))) j++;
        return json.substring(i, j);
    }

    private void pickFiles() {
        if (busy) return;
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .setType("*/*").addCategory(Intent.CATEGORY_OPENABLE)
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), REQ_FILES);
    }

    private void pickFolder() {
        if (busy) return;
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE), REQ_FOLDER);
    }

    private void pastePairingLink() {
        ClipboardManager cm = getSystemService(ClipboardManager.class);
        if (cm == null || !cm.hasPrimaryClip() || cm.getPrimaryClip().getItemAt(0).getText() == null) {
            notice("Click Copy Link on Windows first.");
            return;
        }
        String raw = cm.getPrimaryClip().getItemAt(0).getText().toString().trim();
        if (raw.startsWith("http://") || raw.startsWith("https://")) {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(raw)));
            return;
        }
        parseAndConfirmUri(Uri.parse(raw));
    }

    private void showPaired(boolean yes) {
        paired = yes;
        pairingView.setVisibility(yes ? View.GONE : View.VISIBLE);
        shareView.setVisibility(yes ? View.VISIBLE : View.GONE);
        heroSub.setText(yes ? "Ready to share • Encrypted TLS 1.3" : "Quick offline sharing on Wi-Fi");
        updateSelectionUi();
        scroll.post(() -> scroll.scrollTo(0, 0));
    }

    private void updateSelectionUi() {
        int n = files.size();
        long total = 0;
        for (QueueItem it : files) total += Math.max(0, it.sizeBytes);
        if (n == 0) {
            selText.setText("Add files or a folder to send");
            selHint.setText("Direct Wi-Fi transfer • Single approval per batch");
        } else {
            String sizeLabel = android.text.format.Formatter.formatFileSize(this, total);
            selText.setText(n + (n == 1 ? " item queued" : " items queued") + " • " + sizeLabel);
            selHint.setText("Add more files/folders or tap Send Batch to PC");
        }
        sendFilesBtn.setVisibility(n > 0 ? View.VISIBLE : View.GONE);
        clearQueueBtn.setVisibility(n > 0 ? View.VISIBLE : View.GONE);

        queueList.removeAllViews();
        int shown = Math.min(n, MAX_VISIBLE_QUEUE_ROWS);
        for (int i = 0; i < shown; i++) {
            final int idx = i;
            QueueItem it = files.get(i);
            LinearLayout row = new LinearLayout(this);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setBackground(pill(CARD, 12, 0xff2a3c58, 1));
            row.setPadding(dp(10), dp(8), dp(8), dp(8));
            LinearLayout.LayoutParams rp = new LinearLayout.LayoutParams(-1, -2);
            rp.topMargin = dp(6);

            LinearLayout info = new LinearLayout(this);
            info.setOrientation(LinearLayout.VERTICAL);
            TextView pathTv = tv(info, it.relPath, 13, WHITE, false);
            pathTv.setSingleLine();
            pathTv.setEllipsize(TextUtils.TruncateAt.MIDDLE);
            tv(info, android.text.format.Formatter.formatFileSize(this, it.sizeBytes), 11, MUTED, false);
            row.addView(info, new LinearLayout.LayoutParams(0, -2, 1f));

            Button rm = new Button(this);
            rm.setText("×");
            rm.setTextSize(15);
            rm.setTypeface(Typeface.DEFAULT_BOLD);
            rm.setTextColor(WHITE);
            rm.setBackground(pill(CARD_ALT, 16, 0, 0));
            rm.setPadding(0, 0, 0, 0);
            rm.setMinWidth(0);
            rm.setMinHeight(0);
            rm.setOnClickListener(v -> {
                if (busy || idx >= files.size()) return;
                files.remove(idx);
                if (files.isEmpty() && retryOp == 11) retryOp = 0;
                updateSelectionUi();
            });
            LinearLayout.LayoutParams rmp = new LinearLayout.LayoutParams(dp(34), dp(34));
            rmp.leftMargin = dp(8);
            row.addView(rm, rmp);
            queueList.addView(row, rp);
        }
        if (n > MAX_VISIBLE_QUEUE_ROWS) {
            TextView more = tv(queueList, "+ " + (n - MAX_VISIBLE_QUEUE_ROWS) + " more queued item(s)", 12, MUTED, false);
            more.setPadding(dp(4), dp(6), dp(4), 0);
        }
        updateRetryVisibility();
    }

    private void updateRetryVisibility() {
        boolean showRetry = !busy && (retryOp == 13 || (retryOp == 11 && !files.isEmpty()));
        retryBtn.setVisibility(showRetry ? View.VISIBLE : View.GONE);
        if (retryOp == 11 && !files.isEmpty()) {
            retryBtn.setText("Retry Send (" + files.size() + " left)");
        } else if (retryOp == 13) {
            retryBtn.setText("Retry Receive");
        }
    }

    private void savePairing(String host, String pin, String pcName) {
        getSharedPreferences(PREFS, MODE_PRIVATE).edit()
                .putString(KEY_IP, host).putString(KEY_CODE, pin).putString(KEY_NAME, pcName).apply();
    }

    private void clearPairing() {
        getSharedPreferences(PREFS, MODE_PRIVATE).edit().clear().apply();
    }

    private void setBusy(boolean v, boolean determinate) {
        busy = v;
        for (Button b : allButtons) { b.setEnabled(!v); b.setAlpha(v ? 0.5f : 1f); }
        progressBar.setIndeterminate(!determinate);
        if (!v) progressBar.setProgress(0);
        progressBar.setVisibility(v ? View.VISIBLE : View.GONE);
        cancelBtn.setVisibility(v ? View.VISIBLE : View.GONE);
        cancelBtn.setEnabled(v);
        cancelBtn.setAlpha(1f);
        updateRetryVisibility();
        if (v) getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    private String key() {
        return code.getText().toString().replace(" ", "").replace("-", "").trim().toLowerCase(Locale.ROOT);
    }

    private void connect() {
        if (busy) return;
        String host = ip.getText().toString().trim(), pin = key();
        if (host.isEmpty()) { ip.setError("Select or enter PC address"); return; }
        if (!pin.matches("[0-9a-f]{32}")) { code.setError("Enter all 32 characters"); return; }
        cancelFlag.set(false);
        setBusy(true, false);
        status.setText("Connecting to PC…");
        new Thread(() -> {
            try (RustLinkEngine e = RustLinkEngine.connect(host, pin, 0)) {
                activeEngine.set(e);
                e.request(null);
                runOnUiThread(() -> {
                    String name = peerTitle.getText().toString();
                    savePairing(host, pin, name.isEmpty() ? "Windows PC" : name);
                    peerSub.setText(host + " • TLS 1.3");
                    showPaired(true);
                    notice("Connected ✓");
                });
            } catch (Exception err) {
                runOnUiThread(() -> {
                    manualBox.setVisibility(View.VISIBLE);
                    notice(err.getMessage() == null ? "Check Wi-Fi and try again" : err.getMessage());
                });
            } finally {
                activeEngine.set(null);
                runOnUiThread(() -> setBusy(false, false));
            }
        }, "rl-connect").start();
    }

    private void notice(String s) {
        status.setText(s);
        Toast.makeText(this, s, Toast.LENGTH_SHORT).show();
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (!busy) { setIntent(intent); accept(intent); }
    }

    private void parseAndConfirmUri(Uri uri) {
        if (uri == null || !"rustlink".equals(uri.getScheme()) || !"pair".equals(uri.getHost())) {
            notice("Not a valid RustLink pairing link. Copy the pairing link from Windows first.");
            return;
        }
        List<String> parts = uri.getPathSegments();
        if (parts.size() != 2 || !parts.get(0).matches("[0-9.,:]{7,160}") || !parts.get(1).matches("[a-f0-9]{32}")) {
            notice("Invalid or outdated QR code. Refresh pairing QR on Windows.");
            return;
        }
        String check = parts.get(1).substring(26).toUpperCase(Locale.ROOT);
        new AlertDialog.Builder(this).setTitle("Match pairing code?")
                .setMessage("Windows shows: " + check + "\n\nConnect only to your own PC.")
                .setPositiveButton("Connect", (d, w) -> {
                    ip.setText(parts.get(0));
                    code.setText(parts.get(1));
                    connect();
                }).setNegativeButton("Cancel", null).show();
    }

    private void accept(Intent i) {
        if (i == null) return;
        if (Intent.ACTION_VIEW.equals(i.getAction())) {
            parseAndConfirmUri(i.getData());
        } else if (Intent.ACTION_SEND.equals(i.getAction()) || Intent.ACTION_SEND_MULTIPLE.equals(i.getAction())) {
            List<Uri> incoming = new ArrayList<>();
            if (i.getClipData() != null) {
                for (int k = 0; k < i.getClipData().getItemCount(); k++) incoming.add(i.getClipData().getItemAt(k).getUri());
            } else if (Intent.ACTION_SEND.equals(i.getAction())) {
                incoming.add(i.getParcelableExtra(Intent.EXTRA_STREAM));
            } else {
                ArrayList<Uri> list = i.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
                if (list != null) incoming.addAll(list);
            }
            if (!incoming.isEmpty()) enqueueDocumentUrisAsync(incoming, "Added from Share");
            if (i.hasExtra(Intent.EXTRA_TEXT)) text.setText(i.getCharSequenceExtra(Intent.EXTRA_TEXT));
        }
    }

    @Override protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (res != RESULT_OK || data == null) return;
        if (req == REQ_FILES) {
            List<Uri> picked = new ArrayList<>();
            if (data.getClipData() != null) {
                for (int k = 0; k < data.getClipData().getItemCount(); k++) picked.add(data.getClipData().getItemAt(k).getUri());
            } else if (data.getData() != null) {
                picked.add(data.getData());
            }
            if (!picked.isEmpty()) enqueueDocumentUrisAsync(picked, null);
        } else if (req == REQ_FOLDER && data.getData() != null) {
            enqueueDocumentTreeAsync(data.getData());
        }
    }

    private boolean containsUri(Uri u) {
        for (QueueItem it : files) {
            if (it.uri.equals(u)) return true;
        }
        return false;
    }

    private void enqueueDocumentUrisAsync(List<Uri> uris, String sourceLabel) {
        status.setText("Inspecting selected files…");
        new Thread(() -> {
            List<QueueItem> resolved = new ArrayList<>();
            for (Uri u : uris) {
                if (u == null || !"content".equals(u.getScheme())) continue;
                String rel = sanitizeRelativePath(fileName(u));
                long sz = resolveExactSize(u, fileSize(u));
                if (sz >= 0) resolved.add(new QueueItem(u, rel, sz));
            }
            runOnUiThread(() -> {
                int added = 0;
                for (QueueItem it : resolved) {
                    if (!containsUri(it.uri)) {
                        files.add(it);
                        added++;
                    }
                }
                if (added > 0 && retryOp == 11) retryOp = 0;
                updateSelectionUi();
                if (added > 0) {
                    notice((sourceLabel != null ? sourceLabel + ": " : "Added ")
                            + added + (added == 1 ? " file" : " files"));
                } else {
                    notice("Selected file(s) already in queue");
                }
            });
        }, "rl-pick").start();
    }

    private void enqueueDocumentTreeAsync(Uri treeUri) {
        status.setText("Scanning folder…");
        new Thread(() -> {
            List<QueueItem> discovered = new ArrayList<>();
            String rootName = "SharedFolder";
            try {
                String rootDocId = DocumentsContract.getTreeDocumentId(treeUri);
                Uri rootDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, rootDocId);
                String queriedRoot = queryDocumentDisplayName(rootDocUri);
                if (!queriedRoot.isEmpty()) rootName = sanitizeSegment(queriedRoot);

                Set<String> visited = new HashSet<>();
                Deque<String[]> stack = new ArrayDeque<>();
                stack.push(new String[]{rootDocId, rootName});
                visited.add(rootDocId);

                String[] proj = new String[]{
                        DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                        DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                        DocumentsContract.Document.COLUMN_MIME_TYPE,
                        DocumentsContract.Document.COLUMN_SIZE
                };

                while (!stack.isEmpty() && discovered.size() < RustLinkEngine.MAX_BATCH_ITEMS) {
                    String[] cur = stack.pop();
                    String parentDocId = cur[0];
                    String prefix = cur[1];
                    Uri childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId);
                    try (Cursor c = getContentResolver().query(childrenUri, proj, null, null, null)) {
                        if (c == null) continue;
                        List<String[]> subdirs = new ArrayList<>();
                        while (c.moveToNext() && discovered.size() < RustLinkEngine.MAX_BATCH_ITEMS) {
                            String childId = c.isNull(0) ? "" : c.getString(0);
                            String disp = c.isNull(1) ? "" : c.getString(1);
                            String mime = c.isNull(2) ? "" : c.getString(2);
                            long sz = c.isNull(3) ? -1L : c.getLong(3);
                            if (childId.isEmpty()) continue;
                            String safeName = sanitizeSegment(disp.isEmpty() ? "item" : disp);
                            String rel = prefix + "/" + safeName;
                            if (DocumentsContract.Document.MIME_TYPE_DIR.equals(mime)) {
                                if (visited.add(childId)) {
                                    subdirs.add(new String[]{childId, rel});
                                }
                            } else {
                                Uri childUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, childId);
                                String checkedRel = sanitizeRelativePath(rel);
                                long exactSize = resolveExactSize(childUri, sz);
                                if (exactSize >= 0) {
                                    discovered.add(new QueueItem(childUri, checkedRel, exactSize));
                                }
                            }
                        }
                        for (int i = subdirs.size() - 1; i >= 0; i--) {
                            stack.push(subdirs.get(i));
                        }
                    } catch (Exception ignored) {}
                }
            } catch (Exception err) {
                runOnUiThread(() -> notice("Cannot read selected folder"));
                return;
            }

            final String folderLabel = rootName;
            runOnUiThread(() -> {
                int added = 0;
                for (QueueItem it : discovered) {
                    if (!containsUri(it.uri)) {
                        files.add(it);
                        added++;
                    }
                }
                if (added > 0 && retryOp == 11) retryOp = 0;
                updateSelectionUi();
                if (discovered.isEmpty()) {
                    notice("No files found in " + folderLabel);
                } else if (added == 0) {
                    notice("Folder files already in queue");
                } else {
                    notice("Added " + added + (added == 1 ? " file" : " files") + " from " + folderLabel);
                }
            });
        }, "rl-tree").start();
    }

    private String queryDocumentDisplayName(Uri docUri) {
        try (Cursor c = getContentResolver().query(docUri,
                new String[]{DocumentsContract.Document.COLUMN_DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && !c.isNull(0)) {
                return c.getString(0);
            }
        } catch (Exception ignored) {}
        return "";
    }

    private String fileName(Uri u) {
        try (Cursor c = getContentResolver().query(u, new String[]{OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst() && !c.isNull(0)) return c.getString(0);
        } catch (Exception ignored) {}
        return "Shared.bin";
    }

    private long fileSize(Uri u) {
        try (Cursor c = getContentResolver().query(u, new String[]{OpenableColumns.SIZE}, null, null, null)) {
            if (c != null && c.moveToFirst() && !c.isNull(0)) return c.getLong(0);
        } catch (Exception ignored) {}
        return -1;
    }

    private long resolveExactSize(Uri u, long hint) {
        if (hint >= 0) return hint;
        try (InputStream is = getContentResolver().openInputStream(u)) {
            if (is == null) return -1;
            byte[] buf = new byte[64 * 1024];
            long total = 0;
            for (int n; (n = is.read(buf)) != -1; ) total += n;
            return total;
        } catch (Exception e) {
            return -1;
        }
    }

    private static String sanitizeSegment(String raw) {
        String s = raw == null ? "" : raw.trim();
        StringBuilder out = new StringBuilder();
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c < 0x20 || c == 0x7f) continue;
            if ((c >= '\u202a' && c <= '\u202e') || (c >= '\u2066' && c <= '\u2069')) continue;
            if (c == '/' || c == '\\' || c == '<' || c == '>' || c == ':'
                    || c == '"' || c == '|' || c == '?' || c == '*') {
                out.append('_');
            } else {
                out.append(c);
            }
        }
        while (out.length() > 0) {
            char tail = out.charAt(out.length() - 1);
            if (tail == ' ' || tail == '.') out.deleteCharAt(out.length() - 1);
            else break;
        }
        String res = out.toString();
        if (res.isEmpty() || ".".equals(res) || "..".equals(res)) res = "item";
        int dot = res.indexOf('.');
        String stem = (dot >= 0 ? res.substring(0, dot) : res).toUpperCase(Locale.ROOT);
        if ("CON".equals(stem) || "PRN".equals(stem) || "AUX".equals(stem) || "NUL".equals(stem)
                || (stem.length() == 4 && (stem.startsWith("COM") || stem.startsWith("LPT"))
                && stem.charAt(3) >= '1' && stem.charAt(3) <= '9')) {
            res = "_" + res;
        }
        return res;
    }

    private static String sanitizeRelativePath(String raw) {
        if (raw == null || raw.trim().isEmpty()) return "Shared.bin";
        String[] parts = raw.replace('\\', '/').split("/");
        List<String> segs = new ArrayList<>();
        for (String p : parts) {
            if (p.isEmpty() || ".".equals(p) || "..".equals(p)) continue;
            segs.add(sanitizeSegment(p));
            if (segs.size() >= 32) break;
        }
        if (segs.isEmpty()) return "Shared.bin";
        String joined = String.join("/", segs);
        return RustLinkEngine.isSafeRelativePath(joined) ? joined : sanitizeSegment(segs.get(segs.size() - 1));
    }

    private void progressBatch(String verb, int itemIndex, int itemCount, String relPath,
                               long batchDone, long batchTotal) {
        long now = android.os.SystemClock.elapsedRealtime();
        if (now - tick < 150 && batchDone != batchTotal) return;
        tick = now;
        runOnUiThread(() -> {
            String itemPrefix = verb + " " + (itemIndex + 1) + "/" + itemCount + " (" + relPath + ")";
            if (batchTotal > 0) {
                int pct = (int) Math.min(100, (batchDone * 100L) / batchTotal);
                progressBar.setIndeterminate(false);
                progressBar.setProgress(pct);
                status.setText(itemPrefix + " • " + pct + "% • "
                        + android.text.format.Formatter.formatFileSize(this, batchDone)
                        + " / " + android.text.format.Formatter.formatFileSize(this, batchTotal));
            } else {
                status.setText(itemPrefix + " • " + android.text.format.Formatter.formatFileSize(this, batchDone));
            }
        });
    }

    private RustLinkEngine.BatchSink createMediaStoreSink() {
        ContentResolver cr = getContentResolver();
        return (itemIndex, itemCount, relPath, itemSizeBytes, batchTotalBytes) -> {
            int slash = relPath.lastIndexOf('/');
            String parentSubdir = slash > 0 ? relPath.substring(0, slash) : "";
            String fileName = slash >= 0 ? relPath.substring(slash + 1) : relPath;
            String storeRel = Environment.DIRECTORY_DOWNLOADS + "/RustLink"
                    + (parentSubdir.isEmpty() ? "" : "/" + parentSubdir);

            ContentValues v = new ContentValues();
            v.put(MediaStore.Downloads.DISPLAY_NAME, fileName);
            v.put(MediaStore.Downloads.RELATIVE_PATH, storeRel);
            v.put(MediaStore.Downloads.IS_PENDING, 1);
            Uri uri = cr.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
            if (uri == null) throw new IOException("Cannot create download for " + relPath);
            OutputStream out;
            try {
                out = cr.openOutputStream(uri);
                if (out == null) throw new IOException("Cannot open download stream for " + relPath);
            } catch (Exception e) {
                cr.delete(uri, null, null);
                throw e instanceof IOException ? (IOException) e : new IOException(e);
            }
            return new RustLinkEngine.BatchSinkHandle() {
                public OutputStream stream() { return out; }
                public void commit() throws IOException {
                    try {
                        out.close();
                    } finally {
                        ContentValues doneVals = new ContentValues();
                        doneVals.put(MediaStore.Downloads.IS_PENDING, 0);
                        cr.update(uri, doneVals, null, null);
                    }
                }
                public void abort() {
                    try { out.close(); } catch (IOException ignored) {}
                    cr.delete(uri, null, null);
                }
            };
        };
    }

    private void cancelTransfer() {
        if (!busy) return;
        cancelFlag.set(true);
        status.setText("Cancelling…");
        RustLinkEngine eng = activeEngine.getAndSet(null);
        if (eng != null) {
            new Thread(() -> {
                try { eng.close(); } catch (IOException ignored) {}
            }, "rl-cancel").start();
        }
    }

    private void retryLastTransfer() {
        if (busy) return;
        if (retryOp == 11 && !files.isEmpty()) runTransfer(11);
        else if (retryOp == 13) runTransfer(13);
    }

    private void runTransfer(int op) {
        String host = ip.getText().toString().trim(), pin = key(), msg = text.getText().toString();
        if (busy || !paired) return;
        if (op == 11 && files.isEmpty()) { notice("Add files or a folder first"); return; }
        if (op == 2 && msg.isEmpty()) { notice("Paste or type text first"); return; }

        cancelFlag.set(false);
        if (op == 11 || op == 13) retryOp = 0;
        setBusy(true, op == 11 || op == 13);
        status.setText(op == 11 ? "Preparing batch…" : op == 13 ? "Requesting Windows queue…" : "Connecting…");

        final List<QueueItem> snapshot = op == 11 ? new ArrayList<>(files) : Collections.emptyList();
        new Thread(() -> {
            int completed = 0;
            try (RustLinkEngine e = RustLinkEngine.connect(host, pin, op)) {
                activeEngine.set(e);
                String summary;
                if (op == 11) {
                    List<RustLinkEngine.BatchUploadItem> batch = new ArrayList<>(snapshot.size());
                    for (QueueItem q : snapshot) {
                        batch.add(new RustLinkEngine.BatchUploadItem(q.relPath, q.sizeBytes,
                                () -> getContentResolver().openInputStream(q.uri)));
                    }
                    RustLinkEngine.BatchResult res = e.uploadBatch(batch, cancelFlag,
                            (idx, cnt, rel, itemDone, itemTot, totDone, totAll) ->
                                    progressBatch("Sending", idx, cnt, rel, totDone, totAll));
                    completed = res.completedCount;
                    summary = "Sent " + completed + (completed == 1 ? " item ✓" : " items ✓");
                } else if (op == 13) {
                    RustLinkEngine.BatchResult res = e.downloadBatch(cancelFlag, createMediaStoreSink(),
                            (idx, cnt, rel, itemDone, itemTot, totDone, totAll) ->
                                    progressBatch("Receiving", idx, cnt, rel, totDone, totAll));
                    completed = res.completedCount;
                    summary = "Saved " + completed + (completed == 1 ? " item" : " items") + " to Downloads/RustLink ✓";
                } else if (op == 2) {
                    e.request(null);
                    e.write(msg, RustLinkEngine.TEXT);
                    e.finish(true);
                    summary = "Text sent ✓";
                } else {
                    e.request(null);
                    String recv = e.read(RustLinkEngine.TEXT);
                    e.finish(false);
                    runOnUiThread(() -> text.setText(recv));
                    summary = "Text received ✓";
                }
                final String finalMsg = summary;
                runOnUiThread(() -> {
                    if (op == 11) {
                        files.clear();
                        retryOp = 0;
                        updateSelectionUi();
                    } else if (op == 13) {
                        retryOp = 0;
                    }
                    notice(finalMsg);
                });
            } catch (Exception err) {
                if (err instanceof RustLinkEngine.BatchTransferException) {
                    completed = ((RustLinkEngine.BatchTransferException) err).completedCount;
                }
                final int doneCount = completed;
                String rawMsg = err.getMessage();
                if (cancelFlag.get()) {
                    rawMsg = op == 11
                            ? "Cancelled after " + doneCount + " item(s) — tap Retry to resume"
                            : "Cancelled after " + doneCount + " item(s)";
                } else if (rawMsg == null || rawMsg.isEmpty()) {
                    rawMsg = "Connection lost — check Wi-Fi and tap Retry";
                } else if (rawMsg.contains("No files selected on Windows")) {
                    rawMsg = "No files selected on Windows — choose files or a folder on PC first";
                }
                final String m = rawMsg;
                runOnUiThread(() -> {
                    if (op == 11 && doneCount > 0 && doneCount <= files.size()) {
                        files.subList(0, doneCount).clear();
                    }
                    if (m.contains("Pair again")) {
                        clearPairing();
                        showPaired(false);
                        discoverWindows();
                    } else if ((op == 11 && !files.isEmpty()) || op == 13) {
                        if (!m.contains("No files selected on Windows") && !m.contains("Declined on Windows")) {
                            retryOp = op;
                        }
                    }
                    updateSelectionUi();
                    notice(m);
                });
            } finally {
                activeEngine.set(null);
                runOnUiThread(() -> setBusy(false, false));
            }
        }, "rl-xfer").start();
    }
}
