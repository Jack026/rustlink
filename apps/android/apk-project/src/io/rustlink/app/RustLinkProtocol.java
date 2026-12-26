package io.rustlink.app;

import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.EOFException;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;

/**
 * Exact wire-compatible implementation of the RustLink v1.0 framed binary protocol ("RSLK").
 * Fixed 20-byte big-endian header with strict payload bounds matching crates/protocol.
 */
public final class RustLinkProtocol {
    public static final byte[] MAGIC = new byte[]{'R', 'S', 'L', 'K'};
    public static final int HEADER_LEN = 20;
    public static final int VERSION_MAJOR = 1;
    public static final int VERSION_MINOR = 0;

    public static final int MAX_CONTROL_BYTES = 1024 * 1024;
    public static final int MAX_DATA_BYTES = 16 * 1024 * 1024;

    public static final int FRAME_HELLO = 1;
    public static final int FRAME_PING = 4;
    public static final int FRAME_PONG = 5;
    public static final int FRAME_TRANSFER_OFFER = 10;
    public static final int FRAME_TRANSFER_ACCEPT = 11;
    public static final int FRAME_TRANSFER_REJECT = 12;
    public static final int FRAME_CHUNK_DATA = 13;
    public static final int FRAME_CHUNK_ACK = 14;
    public static final int FRAME_TRANSFER_COMPLETE = 15;
    public static final int FRAME_CLIPBOARD_EVENT = 20;

    public static final int FLAG_COMPRESSED = 1 << 0;
    public static final int FLAG_END_OF_STREAM = 1 << 2;

    public static final int DEFAULT_PORT = 53317;
    public static final int DISCOVERY_PORT = 53318;

    private RustLinkProtocol() {}

    public static final class Frame {
        public final int type;
        public final int flags;
        public final long streamId;
        public final byte[] payload;

        public Frame(int type, int flags, long streamId, byte[] payload) {
            this.type = type;
            this.flags = flags;
            this.streamId = streamId;
            this.payload = payload;
        }
    }

    public static void writeFrame(DataOutputStream out, Frame f) throws IOException {
        int max = (f.type == FRAME_CHUNK_DATA) ? MAX_DATA_BYTES : MAX_CONTROL_BYTES;
        if (f.payload.length > max) {
            throw new IOException("Frame payload exceeds maximum allowed size");
        }
        out.write(MAGIC);
        out.writeByte(VERSION_MAJOR);
        out.writeByte(VERSION_MINOR);
        out.writeByte(f.type);
        out.writeByte(f.flags);
        out.writeLong(f.streamId);
        out.writeInt(f.payload.length);
        if (f.payload.length > 0) {
            out.write(f.payload);
        }
        out.flush();
    }

    public static Frame readFrame(DataInputStream in) throws IOException {
        byte[] hdr = new byte[HEADER_LEN];
        try {
            in.readFully(hdr);
        } catch (EOFException e) {
            return null;
        }
        if (hdr[0] != 'R' || hdr[1] != 'S' || hdr[2] != 'L' || hdr[3] != 'K') {
            throw new IOException("Invalid RustLink frame magic");
        }
        int major = hdr[4] & 0xFF;
        if (major != VERSION_MAJOR) {
            throw new IOException("Incompatible RustLink protocol major version: " + major);
        }
        int type = hdr[6] & 0xFF;
        int flags = hdr[7] & 0xFF;
        long streamId = readU64(hdr, 8);
        int len = readI32(hdr, 16);
        int max = (type == FRAME_CHUNK_DATA) ? MAX_DATA_BYTES : MAX_CONTROL_BYTES;
        if (len < 0 || len > max) {
            throw new IOException("Frame payload length out of bounds: " + len);
        }
        byte[] payload = new byte[len];
        if (len > 0) {
            in.readFully(payload);
        }
        return new Frame(type, flags, streamId, payload);
    }

    public static byte[] encodeHello(byte[] deviceId32, String alias, int kindByte, int caps, int port) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream(64);
        DataOutputStream dos = new DataOutputStream(bos);
        dos.write(deviceId32, 0, 32);
        dos.writeByte(kindByte);
        dos.writeInt(caps);
        dos.writeShort(port);
        byte[] aliasBytes = alias.getBytes(StandardCharsets.UTF_8);
        if (aliasBytes.length > 128) {
            aliasBytes = Arrays.copyOf(aliasBytes, 128);
        }
        dos.writeInt(aliasBytes.length);
        dos.write(aliasBytes);
        return bos.toByteArray();
    }

    public static byte[] encodeTransferOffer(byte[] transferId16, long sizeBytes, long mtimeSecs,
                                             int chunkSize, byte[] blake3Hash32, String safeRelPath) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream(128);
        DataOutputStream dos = new DataOutputStream(bos);
        dos.write(transferId16, 0, 16);
        dos.writeLong(sizeBytes);
        dos.writeByte(1);
        dos.writeLong(mtimeSecs);
        dos.writeInt(chunkSize);
        dos.writeByte(1);
        dos.write(blake3Hash32, 0, 32);
        byte[] pathBytes = safeRelPath.getBytes(StandardCharsets.UTF_8);
        dos.writeInt(pathBytes.length);
        dos.write(pathBytes);
        return bos.toByteArray();
    }

    public static byte[] encodeTransferAccept(byte[] transferId16, boolean accepted, byte[] bitmap, String reason) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream(64 + bitmap.length);
        DataOutputStream dos = new DataOutputStream(bos);
        dos.write(transferId16, 0, 16);
        dos.writeByte(accepted ? 1 : 0);
        dos.writeInt(bitmap.length);
        dos.write(bitmap);
        byte[] r = reason.getBytes(StandardCharsets.UTF_8);
        dos.writeInt(r.length);
        dos.write(r);
        return bos.toByteArray();
    }

    public static byte[] encodeChunkData(byte[] transferId16, int chunkIdx, long offset,
                                         int uncompressedLen, byte[] chunkHash32, byte[] data) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream(68 + data.length);
        DataOutputStream dos = new DataOutputStream(bos);
        dos.write(transferId16, 0, 16);
        dos.writeInt(chunkIdx);
        dos.writeLong(offset);
        dos.writeInt(uncompressedLen);
        dos.write(chunkHash32, 0, 32);
        dos.writeInt(data.length);
        dos.write(data);
        return bos.toByteArray();
    }

    public static byte[] encodeChunkAck(byte[] transferId16, int chunkIdx, boolean ok) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream(21);
        DataOutputStream dos = new DataOutputStream(bos);
        dos.write(transferId16, 0, 16);
        dos.writeInt(chunkIdx);
        dos.writeByte(ok ? 1 : 0);
        return bos.toByteArray();
    }

    public static byte[] encodeTransferComplete(byte[] transferId16, long totalBytes, byte[] fileHash32) throws IOException {
        ByteArrayOutputStream bos = new ByteArrayOutputStream(56);
        DataOutputStream dos = new DataOutputStream(bos);
        dos.write(transferId16, 0, 16);
        dos.writeLong(totalBytes);
        dos.write(fileHash32, 0, 32);
        return bos.toByteArray();
    }

    /** Strict cross-platform path validation mirroring crates/core/src/path.rs. */
    public static boolean isSafeRelativePath(String raw) {
        if (raw == null || raw.isEmpty() || raw.length() > 4096) return false;
        if (raw.startsWith("/") || raw.startsWith("\\")) return false;
        if (raw.length() >= 2 && Character.isLetter(raw.charAt(0)) && raw.charAt(1) == ':') return false;
        String[] parts = raw.split("[/\\\\]", -1);
        for (String p : parts) {
            if (p.isEmpty() || ".".equals(p) || "..".equals(p) || p.length() > 255) return false;
            if (p.endsWith(" ") || p.endsWith(".")) return false;
            for (int i = 0; i < p.length(); i++) {
                char c = p.charAt(i);
                if (c < 0x20 || "<>:\"/\\|?*".indexOf(c) >= 0) return false;
            }
            String upper = p.split("\\.", 2)[0].trim().toUpperCase();
            if ("CON".equals(upper) || "PRN".equals(upper) || "AUX".equals(upper) || "NUL".equals(upper)
                    || upper.matches("^(COM|LPT)[1-9]$")) {
                return false;
            }
        }
        return true;
    }

    public static String toHex(byte[] bytes) {
        StringBuilder sb = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) {
            sb.append(String.format("%02x", b & 0xFF));
        }
        return sb.toString();
    }

    public static byte[] hexToBytes(String hex) {
        int len = hex.length();
        byte[] out = new byte[len / 2];
        for (int i = 0; i < len; i += 2) {
            out[i / 2] = (byte) ((Character.digit(hex.charAt(i), 16) << 4)
                    + Character.digit(hex.charAt(i + 1), 16));
        }
        return out;
    }

    private static long readU64(byte[] b, int off) {
        long v = 0;
        for (int i = 0; i < 8; i++) {
            v = (v << 8) | (b[off + i] & 0xFFL);
        }
        return v;
    }

    private static int readI32(byte[] b, int off) {
        return ((b[off] & 0xFF) << 24)
                | ((b[off + 1] & 0xFF) << 16)
                | ((b[off + 2] & 0xFF) << 8)
                | (b[off + 3] & 0xFF);
    }
}
