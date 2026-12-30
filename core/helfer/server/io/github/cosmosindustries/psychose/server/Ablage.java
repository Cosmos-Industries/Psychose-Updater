package io.github.cosmosindustries.psychose.server;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.GeneralSecurityException;
import java.security.KeyFactory;
import java.security.MessageDigest;
import java.security.Signature;
import java.security.spec.X509EncodedKeySpec;
import java.util.ArrayDeque;
import java.util.Arrays;
import java.util.Base64;
import java.util.HexFormat;
import java.util.List;

/**
 * Bewahrt Berichte auf. Sie sind für den Admin verschlüsselt, der Server kann sie nicht lesen.
 * Holen und löschen darf sie nur, wer mit dem Admin-Schlüssel unterschreibt.
 */
final class Ablage {
    static final byte OK = 0, MISSING = 1, FULL = 2, WRONG = 3, DENIED = 4, CLOCK = 5, BROKEN = 6;
    private static final byte[] MAGIC = {'P', 'S', 'Y', '1'};
    private static final int REPORTS = 200, PER_HOUR = 40, HEAD = 8 << 10;
    private static final long TOLERANCE = 15 * 60;

    private final Path dir;
    private final ArrayDeque<Long> recent = new ArrayDeque<>();

    Ablage(Path dir) {
        this.dir = dir;
    }

    byte[] answer(byte[] in) throws IOException {
        if (in.length < 5 || !Arrays.equals(in, 0, 4, MAGIC, 0, 4)) return new byte[] {WRONG};
        byte[] data = Arrays.copyOfRange(in, 5, in.length);
        return switch (in[4]) {
            case 1 -> file(dir.resolve("server.json"));
            case 2 -> new byte[] {store(data)};
            case 3, 4, 5 -> admin(in[4], data);
            default -> new byte[] {WRONG};
        };
    }

    private static byte[] file(Path p) throws IOException {
        if (!Files.isRegularFile(p)) return new byte[] {MISSING};
        byte[] b = Files.readAllBytes(p);
        return ByteBuffer.allocate(b.length + 1).put(OK).put(b).array();
    }

    private static int head(byte[] b) {
        return b.length < 2 ? -1 : (b[0] & 0xff) << 8 | b[1] & 0xff;
    }

    private List<Path> list() throws IOException {
        Path d = dir.resolve("berichte");
        if (!Files.isDirectory(d)) return List.of();
        try (var s = Files.list(d)) {
            return s.filter(p -> p.getFileName().toString().endsWith(".bin")).toList();
        }
    }

    private byte store(byte[] b) throws IOException {
        int head = head(b);
        if (head < 1 || head > HEAD || b.length < head + 3) return WRONG;
        String id;
        try {
            id = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(b), 0, 8);
        } catch (GeneralSecurityException e) {
            throw new IOException(e);
        }
        Path to = dir.resolve("berichte").resolve(id + ".bin");
        if (Files.exists(to)) return OK;
        long now = System.currentTimeMillis();
        while (!recent.isEmpty() && now - recent.peek() > 3_600_000) recent.poll();
        if (recent.size() >= PER_HOUR || list().size() >= REPORTS) return FULL;
        recent.add(now);
        Files.createDirectories(to.getParent());
        Path tmp = to.resolveSibling(id + ".tmp");
        Files.write(tmp, b);
        Files.move(tmp, to, StandardCopyOption.REPLACE_EXISTING);
        System.out.println("[Psychose] Neue Nachricht an den Admin");
        return OK;
    }

    private byte[] admin(byte op, byte[] b) throws IOException {
        if (b.length != 104 && b.length != 120) return new byte[] {WRONG};
        byte[] key = Arrays.copyOf(b, 32), sig = Arrays.copyOfRange(b, 40, 104), id = Arrays.copyOfRange(b, 104, b.length);
        long time = ByteBuffer.wrap(b, 32, 8).getLong();
        byte[] text = "psychose-berichte".getBytes(StandardCharsets.UTF_8);
        byte[] signed = ByteBuffer.allocate(text.length + 9 + id.length).put(text).put(op).putLong(time).put(id).array();
        if (!known(key) || !valid(key, sig, signed)) return new byte[] {DENIED};
        if (Math.abs(System.currentTimeMillis() / 1000 - time) > TOLERANCE) return new byte[] {CLOCK};
        if (op == 3) {
            var out = new ByteArrayOutputStream();
            out.write(OK);
            for (Path p : list()) {
                byte[] c = Files.readAllBytes(p);
                String name = p.getFileName().toString();
                if (name.length() != 20 || head(c) < 1 || c.length < head(c) + 2) continue;
                out.write(name.substring(0, 16).getBytes(StandardCharsets.US_ASCII));
                out.write(ByteBuffer.allocate(8).putLong(Files.getLastModifiedTime(p).toMillis() / 1000).array());
                out.write(c, 0, head(c) + 2);
            }
            return out.toByteArray();
        }
        String name = new String(id, StandardCharsets.US_ASCII);
        if (!name.matches("[0-9a-f]{16}")) return new byte[] {WRONG};
        Path p = dir.resolve("berichte").resolve(name + ".bin");
        if (op == 4) return file(p);
        return new byte[] {Files.deleteIfExists(p) ? OK : MISSING};
    }

    private boolean known(byte[] key) throws IOException {
        Path f = dir.resolve("schluessel.txt");
        String k = Base64.getEncoder().encodeToString(key);
        return Files.isRegularFile(f) && Files.readAllLines(f).stream().anyMatch(l -> l.trim().equals(k));
    }

    private static boolean valid(byte[] key, byte[] sig, byte[] text) {
        try {
            byte[] start = HexFormat.of().parseHex("302a300506032b6570032100");
            byte[] der = ByteBuffer.allocate(44).put(start).put(key).array();
            Signature s = Signature.getInstance("Ed25519");
            s.initVerify(KeyFactory.getInstance("Ed25519").generatePublic(new X509EncodedKeySpec(der)));
            s.update(text);
            return s.verify(sig);
        } catch (GeneralSecurityException e) {
            return false;
        }
    }
}
