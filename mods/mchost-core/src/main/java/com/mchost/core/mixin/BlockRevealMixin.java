package com.mchost.core.mixin;

import com.mchost.core.AntiXrayObfuscator;
import com.mchost.core.MchostCore;
import net.minecraft.core.BlockPos;
import net.minecraft.network.protocol.game.ClientboundBlockUpdatePacket;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.level.Level;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Target terverifikasi dari sumber 26.1.2: {@code Level.setBlock(..., int)}
 * (4-arg) adalah titik semua perubahan blok server. Setelah perubahan
 * yang membuka ruang (menjadi udara / tidak occluding), ore tersembunyi
 * di keenam tetangganya dikirim ulang sebagai block-update asli ke semua
 * pemain — jadi ore yang tadinya disamarkan muncul tepat saat ruang di
 * sebelahnya ditambang pemain, tanpa perlu relog.
 */
@Mixin(Level.class)
public abstract class BlockRevealMixin {

    private static final int[][] NEIGHBORS = {
            {1, 0, 0}, {-1, 0, 0}, {0, 1, 0}, {0, -1, 0}, {0, 0, 1}, {0, 0, -1}
    };

    @Inject(method = "setBlock", at = @At("TAIL"))
    private void mchost$revealNeighborOres(BlockPos pos, BlockState state, int flags,
                                           CallbackInfoReturnable<Boolean> cir) {
        if (!cir.getReturnValue()) return;
        if (!(state.isAir() || !state.canOcclude())) return;
        Level self = (Level) (Object) this;
        if (!(self instanceof ServerLevel serverLevel)) return;
        if (!MchostCore.ANTIXRAY.isEnabled()) return;
        for (int[] d : NEIGHBORS) {
            BlockPos npos = AntiXrayObfuscator.neighbor(pos, d[0], d[1], d[2]);
            BlockState nstate = serverLevel.getBlockState(npos);
            if (AntiXrayObfuscator.isHiddenOreState(nstate)) {
                ClientboundBlockUpdatePacket packet = new ClientboundBlockUpdatePacket(npos, nstate);
                for (ServerPlayer player : serverLevel.getServer().getPlayerList().getPlayers()) {
                    player.connection.send(packet);
                }
            }
        }
    }
}
