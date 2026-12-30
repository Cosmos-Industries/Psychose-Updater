package io.github.cosmosindustries.psychose.server;

import io.netty.channel.Channel;
import io.netty.channel.ChannelFuture;
import io.netty.channel.ChannelHandlerContext;
import io.netty.channel.ChannelInboundHandlerAdapter;
import java.nio.file.Path;
import java.util.List;
import net.minecraft.server.network.ServerConnectionListener;
import net.neoforged.fml.common.Mod;
import net.neoforged.neoforge.common.NeoForge;
import net.neoforged.neoforge.event.server.ServerStartedEvent;

/**
 * Nimmt Feedback und Fehlerberichte auf dem Minecraft-Port an, damit der Tunnel zum Server keinen weiteren Port braucht.
 * Geht hier etwas schief, läuft der Server ohne Briefkasten weiter.
 */
@Mod("psychose_server")
public class Briefkasten {
    public Briefkasten() {
        NeoForge.EVENT_BUS.addListener(ServerStartedEvent.class, e -> {
            try {
                int n = attach(e.getServer().getConnection(), new Ablage(Path.of("psychose-server")));
                System.out.println("[Psychose] " + (n > 0 ? "Feedback und Fehlerberichte kommen auf dem Minecraft-Port an" : "Kein Minecraft-Port offen, Feedback kommt nicht an"));
            } catch (Throwable t) {
                System.out.println("[Psychose] Feedback kommt nicht an, Minecraft startet normal: " + t);
            }
        });
    }

    private static int attach(ServerConnectionListener c, Ablage ablage) throws Exception {
        if (c == null) return 0;
        var f = ServerConnectionListener.class.getDeclaredField("channels");
        f.setAccessible(true);
        int n = 0;
        for (Object o : List.copyOf((List<?>) f.get(c))) {
            Channel ch = ((ChannelFuture) o).channel();
            ch.pipeline().addFirst("psychose", new ChannelInboundHandlerAdapter() {
                @Override
                public void channelRead(ChannelHandlerContext ctx, Object msg) {
                    if (msg instanceof Channel player) player.pipeline().addFirst("psychose", new Weiche(ablage));
                    ctx.fireChannelRead(msg);
                }
            });
            n++;
        }
        return n;
    }
}
