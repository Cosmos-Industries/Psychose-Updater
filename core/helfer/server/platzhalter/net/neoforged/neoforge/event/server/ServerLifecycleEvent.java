// Nur zum Übersetzen, im Spiel kommt diese Klasse aus Minecraft, NeoForge oder Netty.
package net.neoforged.neoforge.event.server;

public abstract class ServerLifecycleEvent extends net.neoforged.bus.api.Event {
    public net.minecraft.server.MinecraftServer getServer() { return null; }
}
