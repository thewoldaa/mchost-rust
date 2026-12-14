package com.mchost.core.mixin;

import com.mchost.core.GraveManager;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Target terverifikasi dari sumber 26.1.2:
 * {@code LivingEntity.dropAllDeathLoot} memanggil
 * {@code dropExperience(level, killer)} setelah dropEquipment.
 * XP orb pemain yang kematiannya ditangani kuburan dibatalkan di sini —
 * jumlahnya disimpan di GraveManager saat dropEquipment ditangani, dan
 * dikembalikan saat pemilik membuka peti kuburannya.
 */
@Mixin(LivingEntity.class)
public abstract class LivingXpMixin {

    @Inject(method = "dropExperience", at = @At("HEAD"), cancellable = true)
    private void mchost$cancelCapturedXp(ServerLevel level, Entity killer, CallbackInfo ci) {
        LivingEntity self = (LivingEntity) (Object) this;
        if (self instanceof ServerPlayer serverPlayer && GraveManager.consumeXpCapture(serverPlayer.getUUID())) {
            ci.cancel();
        }
    }
}
