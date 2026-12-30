// Nur zum Übersetzen, im Spiel kommt diese Klasse aus Minecraft, NeoForge oder Netty.
package io.netty.buffer;

public abstract class ByteBuf {
    public abstract int readableBytes();
    public abstract int readerIndex();
    public abstract byte getByte(int i);
    public abstract ByteBuf writeByte(int b);
    public abstract ByteBuf writeBytes(ByteBuf b);
    public abstract ByteBuf writeBytes(byte[] b);
    public abstract ByteBuf getBytes(int i, byte[] b);
    public boolean release() { return false; }
}
