package com.mchost.core.mixin;

import com.mchost.core.GraveManager;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Target terverifikasi dari sumber 26.1.2 (genSources):
 * {@code Player.dropEquipment(ServerLevel)} adalah titik vanilla
 * menjatuhkan seluruh isi inventory pemain yang mati
 * ({@code inventory.dropAll()}), dipanggil dari
 * {@code LivingEntity.dropAllDeathLoot}. Di sini drop itu dibatalkan dan
 * isinya dipindah ke peti kuburan oleh {@link GraveManager}.
 * XP orb tetap seperti vanilla (jatuh di lokasi kematian).
 */
@Mixin(Player.class)
public abstract class PlayerDeathMixin {

    @Inject(method = "dropEquipment", at = @At("HEAD"), cancellable = true)
    private void mchost$graveInsteadOfScatter(ServerLevel level, CallbackInfo ci) {
        Player self = (Player) (Object) this;
        if (self instanceof ServerPlayer serverPlayer && GraveManager.handleDeath(serverPlayer, level)) {
            ci.cancel();
        }
    }
}
