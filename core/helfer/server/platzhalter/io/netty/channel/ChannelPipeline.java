// Nur zum Übersetzen, im Spiel kommt diese Klasse aus Minecraft, NeoForge oder Netty.
package io.netty.channel;

public interface ChannelPipeline {
    ChannelPipeline addFirst(String name, ChannelHandler h);
    ChannelPipeline remove(ChannelHandler h);
}
