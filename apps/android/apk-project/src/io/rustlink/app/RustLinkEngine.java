package io.rustlink.app;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.cert.CertificateException;
import java.security.cert.X509Certificate;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;
import javax.net.ssl.*;

/**
 * High-speed TLS 1.3 client supporting RLP3 (1 MiB blocks, single-buffer framed writes,
 * TCP_NODELAY, 4 MiB socket buffers, AES-128-GCM preference) with backward-compatible RLP2.
 */
final class RustLinkEngine implements Closeable {
    static final int BLOCK_V2 = 128 * 1024;
    static final int BLOCK = 1024 * 1024;
    static final int TEXT = 1024 * 1024;
    static final int SOCK_BUF = 4 * 1024 * 1024;
    static final int MAX_BATCH_ITEMS = 10_000;
    static final int MAX_REL_PATH_BYTES = 4096;

    interface Progress { void update(long bytes); }
    interface StreamOpener { InputStream open() throws IOException; }
    interface BatchProgress {
        void update(int itemIndex, int itemCount, String relativePath,
                    long itemBytes, long itemTotalBytes,
                    long batchBytes, long batchTotalBytes);
    }
    interface BatchSinkHandle {
        OutputStream stream();
        void commit() throws IOException;
        void abort();
    }
    interface BatchSink {
        BatchSinkHandle open(int itemIndex, int itemCount, String relativePath,
                             long itemSizeBytes, long batchTotalBytes) throws IOException;
    }

    static final class BatchUploadItem {
        final String relativePath;
        final long sizeBytes;
        final StreamOpener opener;

        BatchUploadItem(String relativePath, long sizeBytes, StreamOpener opener) {
            this.relativePath = relativePath;
            this.sizeBytes = sizeBytes;
            this.opener = opener;
        }
    }

    static final class BatchResult {
        final int completedCount;
        final long totalBytes;

        BatchResult(int completedCount, long totalBytes) {
            this.completedCount = completedCount;
            this.totalBytes = totalBytes;
        }
    }

    static final class BatchTransferException extends IOException {
        private static final long serialVersionUID = 1L;
        final int completedCount;

        BatchTransferException(String message, int completedCount) {
            super(message);
            this.completedCount = completedCount;
        }

        BatchTransferException(String message, int completedCount, Throwable cause) {
            super(message, cause);
            this.completedCount = completedCount;
        }
    }

    private final SSLSocket socket;
    private final DataInputStream in;
    private final DataOutputStream out;
    private final int blockSize;
    private final boolean fastV3;

    static RustLinkEngine connect(String addresses, String code, int op) throws Exception {
        return connect(addresses, code, op, 45319, true);
    }

    static RustLinkEngine connect(String addresses, String code, int op, int port) throws Exception {
        return connect(addresses, code, op, port, true);
    }

    static RustLinkEngine connect(String addresses, String code, int op, int port, boolean fastV3) throws Exception {
        if (!code.matches("[0-9a-f]{32}")) {
            throw new IOException("Enter the 32 characters shown on Windows");
        }
        SSLContext context = SSLContext.getInstance("TLSv1.3");
        context.init(null, new TrustManager[]{new X509TrustManager() {
            public X509Certificate[] getAcceptedIssuers() { return new X509Certificate[0]; }
            public void checkClientTrusted(X509Certificate[] c, String type) throws CertificateException {
                throw new CertificateException("Client certificates unsupported");
            }
            public void checkServerTrusted(X509Certificate[] chain, String type) throws CertificateException {
                try {
                    byte[] digest = MessageDigest.getInstance("SHA-256").digest(chain[0].getEncoded());
                    for (int i = 0; i < 10; i++) {
                        if ((digest[i] & 255) != Integer.parseInt(code.substring(i * 2, i * 2 + 2), 16)) {
                            throw new CertificateException("PC code changed");
                        }
                    }
                } catch (Exception e) {
                    throw new CertificateException("Check the PC code", e);
                }
            }
        }}, null);

        String[] rawHosts = addresses.split(",");
        if (rawHosts.length > 8) throw new IOException("Too many addresses");
        List<InetSocketAddress> validHosts = new ArrayList<>();
        for (String h : rawHosts) {
            String trimmed = h.trim();
            String ipPart = trimmed;
            int targetPort = port;
            int colon = trimmed.indexOf(':');
            if (colon > 0 && colon < trimmed.length() - 1) {
                ipPart = trimmed.substring(0, colon);
                try {
                    int parsed = Integer.parseInt(trimmed.substring(colon + 1));
                    if (parsed > 0 && parsed <= 65535) targetPort = parsed;
                } catch (NumberFormatException ignored) {
                    continue;
                }
            }
            if (ipPart.matches("([0-9]{1,3}\\.){3}[0-9]{1,3}")) {
                validHosts.add(new InetSocketAddress(ipPart, targetPort));
            }
        }
        if (validHosts.isEmpty()) throw new IOException("Enter your PC IPv4 address");

        // Race all candidate PC IPv4 endpoints in parallel so virtual adapters never stall UX.
        ExecutorService pool = Executors.newFixedThreadPool(validHosts.size());
        CompletionService<SSLSocket> cs = new ExecutorCompletionService<>(pool);
        AtomicReference<SSLSocket> winner = new AtomicReference<>();
        List<Future<SSLSocket>> futures = new ArrayList<>();
        for (InetSocketAddress target : validHosts) {
            futures.add(cs.submit(() -> {
                SSLSocket s = (SSLSocket) context.getSocketFactory().createSocket();
                try {
                    try { s.setReceiveBufferSize(SOCK_BUF); } catch (IOException ignored) {}
                    try { s.setSendBufferSize(SOCK_BUF); } catch (IOException ignored) {}
                    s.setTcpNoDelay(true);
                    s.connect(target, 3000);
                    s.setSoTimeout(4000);
                    s.setEnabledProtocols(new String[]{"TLSv1.3"});
                    // Prefer hardware-accelerated AES-128-GCM when supported.
                    List<String> preferred = new ArrayList<>();
                    for (String csName : s.getSupportedCipherSuites()) {
                        if ("TLS_AES_128_GCM_SHA256".equals(csName)) preferred.add(0, csName);
                        else if (csName.startsWith("TLS_CHACHA20_") || csName.equals("TLS_AES_256_GCM_SHA384")) preferred.add(csName);
                    }
                    if (!preferred.isEmpty()) {
                        s.setEnabledCipherSuites(preferred.toArray(new String[0]));
                    }
                    s.startHandshake();
                    if (!winner.compareAndSet(null, s)) {
                        s.close();
                        throw new IOException("Already connected via faster address");
                    }
                    return s;
                } catch (IOException e) {
                    try { s.close(); } catch (IOException ignored) {}
                    throw e;
                }
            }));
        }

        IOException last = new IOException("PC unavailable. Check Wi-Fi and Windows TCP port " + port);
        SSLSocket chosen = null;
        try {
            for (int i = 0; i < futures.size(); i++) {
                try {
                    chosen = cs.take().get();
                    if (chosen != null) break;
                } catch (ExecutionException ex) {
                    Throwable cause = ex.getCause();
                    if (cause instanceof SSLHandshakeException) {
                        last = new IOException("Pair again with the current PC code", cause);
                    } else if (cause instanceof IOException && !String.valueOf(cause.getMessage()).contains("faster address")) {
                        last = new IOException("PC unavailable. Check both devices are on the same Wi-Fi/hotspot.", cause);
                    }
                }
            }
        } finally {
            for (Future<SSLSocket> f : futures) {
                f.cancel(true);
            }
            pool.shutdownNow();
        }

        if (chosen == null) throw last;
        try {
            return new RustLinkEngine(chosen, code, op, fastV3);
        } catch (IOException e) {
            chosen.close();
            throw e;
        }
    }

    private RustLinkEngine(SSLSocket s, String code, int op, boolean fastV3) throws IOException {
        socket = s;
        s.setSoTimeout(120000);
        this.fastV3 = fastV3;
        blockSize = fastV3 ? BLOCK : BLOCK_V2;
        in = new DataInputStream(new BufferedInputStream(s.getInputStream(), blockSize));
        out = new DataOutputStream(new BufferedOutputStream(s.getOutputStream(), blockSize));
        out.writeBytes((fastV3 ? "RLP3" : "RLP2") + code.substring(20));
        out.writeByte(op);
    }

    static boolean isSafeRelativePath(String rel) {
        if (rel == null || rel.isEmpty()) return false;
        byte[] utf8 = rel.getBytes(StandardCharsets.UTF_8);
        if (utf8.length == 0 || utf8.length > MAX_REL_PATH_BYTES) return false;
        if (rel.startsWith("/") || rel.endsWith("/")) return false;
        for (int i = 0; i < rel.length(); i++) {
            char c = rel.charAt(i);
            if (c < 0x20 || c == 0x7f) return false;
            if (c == '\\' || c == ':' || c == '<' || c == '>' || c == '"'
                    || c == '|' || c == '?' || c == '*') {
                return false;
            }
            if ((c >= '\u202a' && c <= '\u202e') || (c >= '\u2066' && c <= '\u2069')) {
                return false;
            }
        }
        String[] segs = rel.split("/", -1);
        if (segs.length == 0 || segs.length > 32) return false;
        for (String seg : segs) {
            if (seg.isEmpty() || ".".equals(seg) || "..".equals(seg)) return false;
            if (seg.endsWith(" ") || seg.endsWith(".")) return false;
            if (isWindowsReservedName(seg)) return false;
        }
        return true;
    }

    private static boolean isWindowsReservedName(String seg) {
        int dot = seg.indexOf('.');
        String stem = (dot >= 0 ? seg.substring(0, dot) : seg).toUpperCase(Locale.ROOT);
        if ("CON".equals(stem) || "PRN".equals(stem) || "AUX".equals(stem) || "NUL".equals(stem)) {
            return true;
        }
        if (stem.length() == 4 && (stem.startsWith("COM") || stem.startsWith("LPT"))) {
            char d = stem.charAt(3);
            return d >= '1' && d <= '9';
        }
        return false;
    }

    void request(String name) throws IOException {
        if (name != null) write(name, 255);
        out.flush();
        int reply = in.readUnsignedByte();
        if (reply != 1) {
            throw new IOException(reply == 2 ? "Pair again with the current QR" : "Declined on Windows");
        }
    }

    void write(String text, int limit) throws IOException {
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        if (bytes.length == 0 || bytes.length > limit) {
            throw new IOException("Empty or oversized text or name");
        }
        out.writeInt(bytes.length);
        out.write(bytes);
    }

    String read(int limit) throws IOException {
        int n = in.readInt();
        if (n <= 0 || n > limit) throw new IOException("Invalid field size");
        byte[] bytes = new byte[n];
        in.readFully(bytes);
        return new String(bytes, StandardCharsets.UTF_8);
    }

    void upload(InputStream src, Progress progress) throws Exception {
        MessageDigest md = MessageDigest.getInstance("SHA-256");
        // Single contiguous `[4-byte len | payload]` buffer halves stream write calls per block.
        byte[] wire = new byte[4 + blockSize];
        long total = 0;
        for (int n; (n = src.read(wire, 4, blockSize)) != -1; ) {
            if (n == 0) continue;
            wire[0] = (byte) (n >>> 24);
            wire[1] = (byte) (n >>> 16);
            wire[2] = (byte) (n >>> 8);
            wire[3] = (byte) n;
            md.update(wire, 4, n);
            out.write(wire, 0, 4 + n);
            total += n;
            progress.update(total);
        }
        out.writeInt(0);
        out.write(md.digest());
    }

    void download(OutputStream dest, Progress progress) throws Exception {
        MessageDigest md = MessageDigest.getInstance("SHA-256");
        byte[] bytes = new byte[blockSize];
        long total = 0;
        for (int n; (n = in.readInt()) != 0; ) {
            if (n < 0 || n > blockSize) throw new IOException("Invalid file block");
            in.readFully(bytes, 0, n);
            md.update(bytes, 0, n);
            dest.write(bytes, 0, n);
            total += n;
            progress.update(total);
        }
        byte[] expected = new byte[32];
        in.readFully(expected);
        if (!MessageDigest.isEqual(expected, md.digest())) {
            throw new IOException("Checksum mismatch");
        }
        dest.flush();
    }

    void finish(boolean sending) throws IOException {
        if (!sending) out.writeByte(1);
        out.flush();
        if (sending && in.readUnsignedByte() != 1) {
            throw new IOException("PC did not confirm receipt");
        }
    }

    BatchResult uploadBatch(List<BatchUploadItem> items, AtomicBoolean cancelFlag, BatchProgress progress)
            throws IOException {
        return uploadBatchInternal(items, cancelFlag, progress, true);
    }

    BatchResult uploadBatchUnchecked(List<BatchUploadItem> items, AtomicBoolean cancelFlag, BatchProgress progress)
            throws IOException {
        return uploadBatchInternal(items, cancelFlag, progress, false);
    }

    private BatchResult uploadBatchInternal(
            List<BatchUploadItem> items,
            AtomicBoolean cancelFlag,
            BatchProgress progress,
            boolean validatePaths) throws IOException {
        if (!fastV3) {
            throw new BatchTransferException("Batch transfer requires RLP3", 0);
        }
        if (items == null || items.isEmpty() || items.size() > MAX_BATCH_ITEMS) {
            throw new BatchTransferException("Select 1 to " + MAX_BATCH_ITEMS + " items", 0);
        }
        long declaredTotal = 0;
        for (BatchUploadItem it : items) {
            if (it == null || it.opener == null) {
                throw new BatchTransferException("Invalid batch item", 0);
            }
            if (validatePaths && !isSafeRelativePath(it.relativePath)) {
                throw new BatchTransferException("Unsafe relative path: " + it.relativePath, 0);
            }
            if (it.sizeBytes < 0) {
                throw new BatchTransferException("Invalid file size for " + it.relativePath, 0);
            }
            if (declaredTotal > Long.MAX_VALUE - it.sizeBytes) {
                throw new BatchTransferException("Batch total size overflow", 0);
            }
            declaredTotal += it.sizeBytes;
        }
        if (cancelFlag != null && cancelFlag.get()) {
            throw new BatchTransferException("Transfer cancelled", 0);
        }

        out.writeInt(items.size());
        out.writeLong(declaredTotal);
        for (BatchUploadItem it : items) {
            write(it.relativePath, MAX_REL_PATH_BYTES);
            out.writeLong(it.sizeBytes);
        }
        out.flush();

        int reply = in.readUnsignedByte();
        if (reply == 2) {
            throw new BatchTransferException("Pair again with the current QR", 0);
        }
        if (reply != 1) {
            throw new BatchTransferException("Declined on Windows", 0);
        }

        int completed = 0;
        long cumulative = 0;
        byte[] wire = new byte[4 + blockSize];
        try {
            for (int i = 0; i < items.size(); i++) {
                if (cancelFlag != null && cancelFlag.get()) {
                    throw new BatchTransferException("Transfer cancelled", completed);
                }
                BatchUploadItem it = items.get(i);
                MessageDigest md = MessageDigest.getInstance("SHA-256");
                long itemSent = 0;
                try (InputStream src = it.opener.open()) {
                    if (src == null) {
                        throw new BatchTransferException("Cannot open " + it.relativePath, completed);
                    }
                    while (true) {
                        if (cancelFlag != null && cancelFlag.get()) {
                            throw new BatchTransferException("Transfer cancelled", completed);
                        }
                        int n = src.read(wire, 4, blockSize);
                        if (n == -1) break;
                        if (n == 0) continue;
                        wire[0] = (byte) (n >>> 24);
                        wire[1] = (byte) (n >>> 16);
                        wire[2] = (byte) (n >>> 8);
                        wire[3] = (byte) n;
                        md.update(wire, 4, n);
                        out.write(wire, 0, 4 + n);
                        itemSent += n;
                        if (progress != null) {
                            progress.update(i, items.size(), it.relativePath,
                                    itemSent, it.sizeBytes, cumulative + itemSent, declaredTotal);
                        }
                    }
                }
                if (itemSent != it.sizeBytes) {
                    throw new BatchTransferException("File size changed during transfer: " + it.relativePath, completed);
                }
                out.writeInt(0);
                out.write(md.digest());
                out.flush();
                if (progress != null && it.sizeBytes == 0) {
                    progress.update(i, items.size(), it.relativePath, 0, 0, cumulative, declaredTotal);
                }
                int ack = in.readUnsignedByte();
                if (ack != 1) {
                    throw new BatchTransferException("PC did not confirm receipt of " + it.relativePath, completed);
                }
                cumulative += it.sizeBytes;
                completed++;
            }
            int finalAck = in.readUnsignedByte();
            if (finalAck != 1) {
                throw new BatchTransferException("PC did not confirm batch receipt", completed);
            }
            return new BatchResult(completed, cumulative);
        } catch (BatchTransferException e) {
            throw e;
        } catch (Exception e) {
            String msg = e.getMessage() == null ? "Batch upload failed" : e.getMessage();
            throw new BatchTransferException(msg, completed, e);
        }
    }

    BatchResult downloadBatch(AtomicBoolean cancelFlag, BatchSink sink, BatchProgress progress)
            throws IOException {
        if (!fastV3) {
            throw new BatchTransferException("Batch transfer requires RLP3", 0);
        }
        out.flush();
        int reply = in.readUnsignedByte();
        if (reply == 3) {
            throw new BatchTransferException("No files selected on Windows", 0);
        }
        if (reply == 2) {
            throw new BatchTransferException("Pair again with the current QR", 0);
        }
        if (reply != 1) {
            throw new BatchTransferException("Declined on Windows", 0);
        }
        int count = in.readInt();
        long totalBytes = in.readLong();
        if (count < 1 || count > MAX_BATCH_ITEMS || totalBytes < 0) {
            throw new BatchTransferException("Invalid batch header from PC", 0);
        }
        int completed = 0;
        long cumulative = 0;
        byte[] buf = new byte[blockSize];
        try {
            for (int i = 0; i < count; i++) {
                if (cancelFlag != null && cancelFlag.get()) {
                    throw new BatchTransferException("Transfer cancelled", completed);
                }
                String relPath = read(MAX_REL_PATH_BYTES);
                if (!isSafeRelativePath(relPath)) {
                    throw new BatchTransferException("Unsafe relative path from PC: " + relPath, completed);
                }
                long itemSize = in.readLong();
                if (itemSize < 0) {
                    throw new BatchTransferException("Invalid item size for " + relPath, completed);
                }
                BatchSinkHandle handle = sink.open(i, count, relPath, itemSize, totalBytes);
                boolean committed = false;
                try {
                    OutputStream dest = handle.stream();
                    MessageDigest md = MessageDigest.getInstance("SHA-256");
                    long itemRecv = 0;
                    for (int n; (n = in.readInt()) != 0; ) {
                        if (cancelFlag != null && cancelFlag.get()) {
                            throw new BatchTransferException("Transfer cancelled", completed);
                        }
                        if (n < 0 || n > blockSize) {
                            throw new BatchTransferException("Invalid file block", completed);
                        }
                        in.readFully(buf, 0, n);
                        md.update(buf, 0, n);
                        dest.write(buf, 0, n);
                        itemRecv += n;
                        if (progress != null) {
                            progress.update(i, count, relPath,
                                    itemRecv, itemSize, cumulative + itemRecv, totalBytes);
                        }
                    }
                    byte[] expected = new byte[32];
                    in.readFully(expected);
                    if (!MessageDigest.isEqual(expected, md.digest())) {
                        throw new BatchTransferException("Checksum mismatch for " + relPath, completed);
                    }
                    if (itemRecv != itemSize) {
                        throw new BatchTransferException("Size mismatch for " + relPath, completed);
                    }
                    dest.flush();
                    handle.commit();
                    committed = true;
                    if (progress != null && itemSize == 0) {
                        progress.update(i, count, relPath, 0, 0, cumulative, totalBytes);
                    }
                    out.writeByte(1);
                    out.flush();
                    cumulative += itemSize;
                    completed++;
                } finally {
                    if (!committed) {
                        handle.abort();
                    }
                }
            }
            out.writeByte(1);
            out.flush();
            return new BatchResult(completed, cumulative);
        } catch (BatchTransferException e) {
            throw e;
        } catch (Exception e) {
            String msg = e.getMessage() == null ? "Batch download failed" : e.getMessage();
            throw new BatchTransferException(msg, completed, e);
        }
    }

    public void close() throws IOException {
        socket.close();
    }
}
