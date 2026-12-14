package com.mchost.core;

import com.google.gson.JsonElement;
import com.mojang.serialization.JsonOps;
import net.fabricmc.fabric.api.event.player.UseBlockCallback;
import net.minecraft.core.BlockPos;
import net.minecraft.network.chat.Component;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.entity.ChestBlockEntity;
import net.minecraft.world.level.gamerules.GameRules;

import java.util.ArrayList;
import java.util.List;
import java.util.UUID;

/**
 * Kuburan pemain: saat mati, isi inventory dipindah ke peti di lokasi
 * kematian (bukan berserakan di tanah). Pemilik membuka petinya sendiri;
 * orang lain ditolak. XP orb tetap jatuh seperti vanilla di lokasi
 * kematian (tepat di dekat kuburannya).
 *
 * Dipanggil dari {@code PlayerDeathMixin} sebelum vanilla menjatuhkan
 * isi inventory. Semua API di sini terverifikasi dari sumber 26.1.2
 * hasil genSources (Inventory.getItem/clearContent, ItemStack.CODEC,
 * PlayerList.broadcastSystemMessage).
 */
public final class GraveManager {
    private GraveManager() {
    }

    /** @return true kalau kematian ditangani kuburan (drop vanilla harus dibatalkan). */
    public static boolean handleDeath(ServerPlayer player, ServerLevel level) {
        if (player.isSpectator()) return false;
        if (level.getGameRules().get(GameRules.KEEP_INVENTORY)) return false;

        List<ItemStack> stacks = snapshot(player);
        if (stacks.isEmpty()) return false;
        clearInventory(player);

        DataStore.Grave grave = new DataStore.Grave();
        grave.id = UUID.randomUUID().toString();
        grave.ownerUuid = player.getUUID().toString();
        grave.ownerName = player.getName().getString();
        grave.dimension = level.dimension().identifier().toString();
        grave.xp = 0;
        for (ItemStack stack : stacks) {
            grave.items.add(serialize(stack));
        }

        BlockPos spot = findGraveSpot(level, player.blockPosition());
        grave.x = spot.getX();
        grave.y = spot.getY();
        grave.z = spot.getZ();
        if (placeChest(level, spot, stacks)) {
            grave.chestPlaced = true;
        } else {
            // Peti tidak bisa ditempatkan (mis. mati di lava/void): jatuhkan
            // item seperti vanilla supaya tidak hilang, catat di record.
            grave.chestPlaced = false;
            for (ItemStack stack : stacks) {
                level.addFreshEntity(new ItemEntity(level, player.getX(), player.getY(), player.getZ(), stack.copy()));
            }
            MchostCore.LOGGER.warn("[mchost-core] kuburan {} tidak bisa ditempatkan di {}/{},{},{} — item dijatuhkan di tempat",
                    grave.ownerName, grave.dimension, grave.x, grave.y, grave.z);
        }
        MchostCore.DATA.graves.add(grave);
        MchostCore.DATA.save();

        String msg = "[mchost] " + grave.ownerName + " mati di (" + grave.x + ", " + grave.y + ", " + grave.z
                + ") — kuburan dibuat! Buka petinya (hanya pemilik) untuk mengambil barang.";
        level.getServer().getPlayerList().broadcastSystemMessage(Component.literal(msg), false);
        return true;
    }

    private static List<ItemStack> snapshot(ServerPlayer player) {
        List<ItemStack> out = new ArrayList<>();
        Inventory inv = player.getInventory();
        for (int i = 0; i < inv.getContainerSize(); i++) {
            ItemStack s = inv.getItem(i);
            if (!s.isEmpty()) out.add(s.copy());
        }
        return out;
    }

    private static void clearInventory(ServerPlayer player) {
        player.getInventory().clearContent();
    }

    /**
     * Cari posisi peti: mulai dari posisi mati, naik-turun mencari blok udara
     * dengan pijakan padat di bawahnya; terakhir coba permukaan tanah.
     */
    static BlockPos findGraveSpot(ServerLevel level, BlockPos death) {
        for (int dy = 0; dy <= 4; dy++) {
            BlockPos up = death.above(dy);
            if (isSpot(level, up)) return up;
            BlockPos down = death.below(dy);
            if (isSpot(level, down)) return down;
        }
        int surface = level.getHeight(net.minecraft.world.level.levelgen.Heightmap.Types.MOTION_BLOCKING, death.getX(), death.getZ());
        BlockPos surf = new BlockPos(death.getX(), surface, death.getZ());
        if (isSpot(level, surf)) return surf;
        return death;
    }

    private static boolean isSpot(ServerLevel level, BlockPos pos) {
        if (pos.getY() < level.getMinY() || pos.getY() >= level.getMaxY()) return false;
        return level.getBlockState(pos).isAir() && level.getBlockState(pos.below()).isSolidRender();
    }

    private static boolean placeChest(ServerLevel level, BlockPos pos, List<ItemStack> stacks) {
        if (!level.setBlock(pos, Blocks.CHEST.defaultBlockState(), 3)) return false;
        if (!(level.getBlockEntity(pos) instanceof ChestBlockEntity chestEntity)) return false;
        int slot = 0;
        for (ItemStack stack : stacks) {
            if (slot >= chestEntity.getContainerSize()) break;
            chestEntity.setItem(slot++, stack.copy());
        }
        chestEntity.setChanged();
        return true;
    }

    /** Penjaga peti kuburan: hanya pemilik yang boleh membuka. */
    public static void registerUseBlockGuard() {
        UseBlockCallback.EVENT.register((player, level, hand, hit) -> {
            if (level.isClientSide()) return InteractionResult.PASS;
            BlockPos pos = hit.getBlockPos();
            DataStore.Grave grave = MchostCore.DATA.graveAt(level.dimension().identifier().toString(), pos.getX(), pos.getY(), pos.getZ());
            if (grave == null) return InteractionResult.PASS;
            if (!grave.ownerUuid.equals(player.getUUID().toString())) {
                player.sendSystemMessage(Component.literal("[mchost] Ini kuburan " + grave.ownerName + " — hanya pemilik yang boleh membuka."));
                return InteractionResult.FAIL;
            }
            return InteractionResult.PASS;
        });
    }

    private static String serialize(ItemStack stack) {
        JsonElement el = ItemStack.CODEC.encodeStart(JsonOps.INSTANCE, stack)
                .resultOrPartial(e -> MchostCore.LOGGER.error("[mchost-core] gagal encode item: {}", e))
                .orElse(null);
        return el == null ? "{}" : el.toString();
    }
}
