package io.rustlink.app;
import java.io.*;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;

public final class PhoneInterop {
    public static void main(String[] args) throws Exception {
        byte[] data = new byte[350001];
        for (int i = 0; i < data.length; i++) data[i] = (byte) i;
        String text = "RustLink ✓ नमस्ते";
        // Tests RLP3 fast path (op 10 = RLP3 16 MiB throughput check), RLP2 backward compat, and rejection cases.
        int[] ops = new int[]{0, 1, 1, 3, 2, 4, 1, 5, 6};
        boolean[] v3 = new boolean[]{true, true, false, true, true, true, true, true, true};
        for (int idx = 0; idx < ops.length; idx++) {
            int op = ops[idx];
            boolean fast = v3[idx];
            String key = args[0];
            if (op == 5) key = key.substring(0, 20) + "ffffffffffff";
            if (op == 6) key = (key.startsWith("a") ? "b" : "a") + key.substring(1);
            try (RustLinkEngine e = RustLinkEngine.connect("127.0.0.1", key, op, Integer.parseInt(args[1]), fast)) {
                e.request(op == 1 ? (idx == 6 ? "bench.bin" : "sample.bin") : null);
                if (op == 0) continue;
                if (op == 1) {
                    if (idx == 6) {
                        byte[] big = new byte[16 * 1024 * 1024];
                        for (int i = 0; i < big.length; i++) big[i] = (byte) (i * 31 + 7);
                        long t0 = System.nanoTime();
                        e.upload(new ByteArrayInputStream(big), n -> {});
                        e.finish(true);
                        long ms = Math.max(1, (System.nanoTime() - t0) / 1_000_000L);
                        System.out.println("RLP3 Java->Rust 16 MiB: " + ms + " ms (" + String.format("%.1f", (16.0 * 1000.0) / ms) + " MiB/s)");
                        continue;
                    } else {
                        e.upload(new ByteArrayInputStream(data), n -> {});
                    }
                }
                if (op == 2) e.write(text, RustLinkEngine.TEXT);
                if (op == 3) {
                    if (!"sample.bin".equals(e.read(255))) throw new AssertionError();
                    ByteArrayOutputStream out = new ByteArrayOutputStream();
                    e.download(out, n -> {});
                    if (!Arrays.equals(out.toByteArray(), data)) throw new AssertionError();
                }
                if (op == 4 && !text.equals(e.read(RustLinkEngine.TEXT))) throw new AssertionError();
                if (op >= 5) throw new AssertionError();
                e.finish(op < 3);
            } catch (IOException error) {
                if (op < 5 || !error.getMessage().contains("Pair again")) throw error;
            }
        }

        // Index 9..11: RLP3 batch upload (op=11), batch download (op=13), and traversal rejection (op=11).
        int port = Integer.parseInt(args[1]);
        String key = args[0];
        byte[] batchA = new byte[1024];
        for (int i = 0; i < batchA.length; i++) batchA[i] = (byte) ((i * 13 + 5) & 0xff);
        byte[] batchB = new byte[1_200_000];
        for (int i = 0; i < batchB.length; i++) batchB[i] = (byte) ((i * 29 + 11) & 0xff);

        // Index 9: op=11 nested 2-file batch upload
        try (RustLinkEngine e = RustLinkEngine.connect("127.0.0.1", key, 11, port, true)) {
            List<RustLinkEngine.BatchUploadItem> items = Arrays.asList(
                    new RustLinkEngine.BatchUploadItem("Batch/a.txt", batchA.length, () -> new ByteArrayInputStream(batchA)),
                    new RustLinkEngine.BatchUploadItem("Batch/sub/b.bin", batchB.length, () -> new ByteArrayInputStream(batchB))
            );
            RustLinkEngine.BatchResult res = e.uploadBatch(items, new AtomicBoolean(false), null);
            if (res.completedCount != 2 || res.totalBytes != batchA.length + batchB.length) {
                throw new AssertionError("Unexpected batch upload result: " + res.completedCount);
            }
        }

        // Index 10: op=13 nested 2-file batch download
        try (RustLinkEngine e = RustLinkEngine.connect("127.0.0.1", key, 13, port, true)) {
            List<String> recvPaths = new ArrayList<>();
            Map<String, byte[]> recvData = new LinkedHashMap<>();
            RustLinkEngine.BatchResult res = e.downloadBatch(new AtomicBoolean(false),
                    (idx, count, relPath, itemSize, totalBytes) -> {
                        ByteArrayOutputStream baos = new ByteArrayOutputStream((int) Math.min(itemSize, 2_000_000L));
                        return new RustLinkEngine.BatchSinkHandle() {
                            public OutputStream stream() { return baos; }
                            public void commit() {
                                recvPaths.add(relPath);
                                recvData.put(relPath, baos.toByteArray());
                            }
                            public void abort() {}
                        };
                    }, null);
            if (res.completedCount != 2) throw new AssertionError("Expected 2 downloaded items");
            if (!Arrays.asList("Batch/a.txt", "Batch/sub/b.bin").equals(recvPaths)) {
                throw new AssertionError("Unexpected relative paths: " + recvPaths);
            }
            if (!Arrays.equals(recvData.get("Batch/a.txt"), batchA)) {
                throw new AssertionError("Batch/a.txt payload mismatch");
            }
            if (!Arrays.equals(recvData.get("Batch/sub/b.bin"), batchB)) {
                throw new AssertionError("Batch/sub/b.bin payload mismatch");
            }
        }

        // Index 11: op=11 traversal path "../evil.txt" must be rejected by server
        boolean rejected = false;
        try (RustLinkEngine e = RustLinkEngine.connect("127.0.0.1", key, 11, port, true)) {
            byte[] evil = "evil".getBytes("UTF-8");
            List<RustLinkEngine.BatchUploadItem> items = Collections.singletonList(
                    new RustLinkEngine.BatchUploadItem("../evil.txt", evil.length, () -> new ByteArrayInputStream(evil))
            );
            e.uploadBatchUnchecked(items, new AtomicBoolean(false), null);
        } catch (IOException expected) {
            rejected = true;
        }
        if (!rejected) {
            throw new AssertionError("Server did not reject traversal path ../evil.txt");
        }
    }
}
