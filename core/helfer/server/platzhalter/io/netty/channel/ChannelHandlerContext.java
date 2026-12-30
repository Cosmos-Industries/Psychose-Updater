// Nur zum Übersetzen, im Spiel kommt diese Klasse aus Minecraft, NeoForge oder Netty.
package io.netty.channel;

public interface ChannelHandlerContext {
    ChannelPipeline pipeline();
    ChannelHandlerContext fireChannelRead(Object msg);
    ChannelHandlerContext fireChannelInactive();
    ChannelFuture writeAndFlush(Object msg);
    ChannelFuture close();
}
