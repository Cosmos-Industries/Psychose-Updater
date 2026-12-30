// Nur zum Übersetzen, im Spiel kommt diese Klasse aus Minecraft, NeoForge oder Netty.
package io.netty.channel;

public interface ChannelFuture {
    Channel channel();
    ChannelFuture addListener(io.netty.util.concurrent.GenericFutureListener l);
}
