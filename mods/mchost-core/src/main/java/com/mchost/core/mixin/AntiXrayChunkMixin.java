package com.mchost.core.mixin;

import com.mchost.core.AntiXrayObfuscator;
import com.mchost.core.MchostCore;
import net.minecraft.network.FriendlyByteBuf;
import net.minecraft.network.protocol.game.ClientboundLevelChunkPacketData;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.LevelChunkSection;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Titik terverifikasi dari sumber 26.1.2:
 * {@code ClientboundLevelChunkPacketData.extractChunkData} menulis setiap
 * {@link LevelChunkSection} ke buffer packet. Mixin ini menulis salinan
 * section yang sudah diobfuskasi (ore tersembunyi diganti penutupnya)
 * untuk section yang mengandung ore terdaftar.
 */
@Mixin(ClientboundLevelChunkPacketData.class)
public abstract class AntiXrayChunkMixin {

    @Inject(method = "extractChunkData", at = @At("HEAD"), cancellable = true)
    private static void mchost$obfuscate(FriendlyByteBuf buffer, LevelChunk chunk, CallbackInfo ci) {
        if (!MchostCore.ANTIXRAY.isEnabled()) {
            return;
        }
        LevelChunkSection[] sections = chunk.getSections();
        for (int i = 0; i < sections.length; i++) {
            AntiXrayObfuscator.obfuscate(sections[i], chunk, i).write(buffer);
        }
        if (buffer.writerIndex() != buffer.capacity()) {
            throw new IllegalStateException("Didn't fill chunk buffer: expected " + buffer.capacity() + " bytes, got " + buffer.writerIndex());
        }
        ci.cancel();
    }
}
