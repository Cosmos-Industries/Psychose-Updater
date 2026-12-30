package io.github.cosmosindustries.psychose.server;

import io.netty.buffer.ByteBuf;
import io.netty.buffer.Unpooled;
import io.netty.channel.ChannelFutureListener;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;

/**
 * Sieht sich den Anfang jeder neuen Verbindung an. Spieler und Statusabfragen gehen unverändert an Minecraft weiter.
 * Unsere Nachrichten beginnen wie eine Statusabfrage, danach folgt aber ein Paket mit der Nummer 0x50, die es dort nicht gibt.
 */
final class Weiche extends ChannelInboundHandlerAdapter {
    static final int PACKET = 0x50;
    static final int MAX = 1 << 20;
    private static final AtomicInteger OPEN = new AtomicInteger();
    // Dateien und Unterschriften nie im Netzwerk-Thread von Minecraft
    private static final ExecutorService WORK = Executors.newSingleThreadExecutor(r -> {
        Thread t = new Thread(r, "Psychose Briefkasten");
        t.setDaemon(true);
        return t;
    });

    private final Ablage ablage;
    private ByteBuf in = Unpooled.buffer();
    private boolean ours;

    Weiche(Ablage ablage) {
        this.ablage = ablage;
    }

    @Override
    public void channelRead(ChannelHandlerContext ctx, Object msg) {
        if (!(msg instanceof ByteBuf b) || in == null) {
            if (ours && msg instanceof ByteBuf rest) rest.release();
            else ctx.fireChannelRead(msg);
            return;
        }
        in.writeBytes(b);
        b.release();
        int size;
        try {
            size = look();
        } catch (RuntimeException e) {
            size = -1;
        }
        if (size == 0) return;
        ByteBuf all = in;
        in = null;
        if (size < 0) {
            if (ours) {
                all.release();
                ctx.close();
                return;
            }
            ctx.fireChannelRead(all);
            ctx.pipeline().remove(this);
            return;
        }
        byte[] data = new byte[size - 1];
        all.getBytes(start + 1, data);
        all.release();
        WORK.execute(() -> {
            byte[] a;
            try {
                a = ablage.answer(data);
            } catch (Exception e) {
                System.out.println("[Psychose] Briefkasten: " + e);
                a = new byte[] {Ablage.BROKEN};
            }
            ByteBuf out = Unpooled.buffer();
            for (int n = a.length + 1; ; n >>>= 7) {
                if (n < 0x80) {
                    out.writeByte(n);
                    break;
                }
                out.writeByte(n & 0x7f | 0x80);
            }
            ctx.writeAndFlush(out.writeByte(PACKET).writeBytes(a)).addListener(ChannelFutureListener.CLOSE);
        });
    }

    @Override
    public void channelInactive(ChannelHandlerContext ctx) {
        if (in != null) in.release();
        in = null;
        if (ours) OPEN.decrementAndGet();
        ctx.fireChannelInactive();
    }

    private int start;

    /** 0: noch warten, unter 0: gehört Minecraft, sonst Länge unseres vollständigen Pakets ab `start`. */
    private int look() {
        int have = in.readableBytes(), base = in.readerIndex();
        // Handshake: Länge, 0x00, …, 1 für Status
        if (have > 0 && in.getByte(base) == (byte) 0xfe) return -1; // Abfrage aus der Zeit vor Minecraft 1.7
        int len = varint(base, have);
        if (len <= 0) return len;
        if (len > 400) return -1;
        int at = start;
        if (have <= at - base) return 0;
        if (in.getByte(at) != 0) return -1;
        if (have < at - base + len) return 0;
        if (in.getByte(at + len - 1) != 1) return -1;
        // Zweites Paket: Länge, Nummer
        int next = at + len;
        len = varint(next, have - (next - base));
        if (len <= 0) return len;
        if (have <= start - base) return 0;
        if (in.getByte(start) != PACKET) return -1;
        if (!ours) {
            ours = true;
            if (OPEN.incrementAndGet() > 8) return -1;
        }
        if (len > MAX) return -1;
        return have < start - base + len ? 0 : len;
    }

    /** Liest eine Zahl und setzt `start` dahinter. 0: unvollständig, -1: ungültig. */
    private int varint(int at, int have) {
        int n = 0;
        for (int i = 0; i < 3; i++) {
            if (i >= have) return 0;
            int b = in.getByte(at + i);
            n |= (b & 0x7f) << 7 * i;
            if (b >= 0) {
                start = at + i + 1;
                return n == 0 ? -1 : n;
            }
        }
        return -1;
    }
}
