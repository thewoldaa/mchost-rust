package com.mchost.core;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.mojang.serialization.JsonOps;
import net.fabricmc.fabric.api.event.player.UseBlockCallback;
import net.minecraft.core.BlockPos;
import net.minecraft.network.chat.Component;
import net.minecraft.server.level.ServerLevel;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.item.ItemEntity;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.entity.ChestBlockEntity;
import net.minecraft.world.level.gamerules.GameRules;

import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ConcurrentHashMap;

/**
 * Kuburan pemain. Alur (semua API terverifikasi dari sumber 26.1.2):
 * mati -> dropEquipment ditangani mixin di sini: isi inventory disalin ke
 * peti di lokasi kematian, inventory dikosongkan, XP orb vanilla dibatalkan
 * (LivingXpMixin) dan jumlahnya disimpan. Pemilik membuka peti ->
 * {@link #claimGrave}: XP dikembalikan, armor terpasang otomatis, item lain
 * kembali ke slot asal/inventory, kelebihan jatuh sebagai item drop di kaki.
 * Orang lain tidak boleh membuka kuburan orang.
 */
public final class GraveManager {
    private GraveManager() {
    }

    /** XP yang baru saja dicaptured kuburan, per UUID pemain; kedaluwarsa 2 detik. */
    private static final Map<UUID, Long> XP_CAPTURES = new ConcurrentHashMap<>();
    private static final long XP_CAPTURE_WINDOW_NANOS = 2_000_000_000L;

    /** Dipanggil LivingXpMixin; true = orb XP ini milik kematian berkuburan, batalkan. */
    public static boolean consumeXpCapture(UUID uuid) {
        Long at = XP_CAPTURES.get(uuid);
        if (at == null) return false;
        if (System.nanoTime() - at > XP_CAPTURE_WINDOW_NANOS) {
            XP_CAPTURES.remove(uuid, at);
            return false;
        }
        return true;
    }

    private record Snapshot(int slot, ItemStack stack) {
    }

    /** @return true kalau kematian ditangani kuburan (drop vanilla harus dibatalkan). */
    public static boolean handleDeath(ServerPlayer player, ServerLevel level) {
        if (player.isSpectator()) return false;
        if (level.getGameRules().get(GameRules.KEEP_INVENTORY)) return false;

        List<Snapshot> snapshot = snapshot(player);
        if (snapshot.isEmpty()) return false;

        BlockPos spot = findGraveSpot(level, player.blockPosition());
        List<ItemStack> stacks = snapshot.stream().map(Snapshot::stack).toList();
        boolean placed = placeChest(level, spot, stacks);

        DataStore.Grave grave = new DataStore.Grave();
        grave.id = UUID.randomUUID().toString();
        grave.ownerUuid = player.getUUID().toString();
        grave.ownerName = player.getName().getString();
        grave.dimension = level.dimension().identifier().toString();
        grave.x = spot.getX();
        grave.y = spot.getY();
        grave.z = spot.getZ();
        grave.chestPlaced = placed;
        grave.claimed = false;
        // Jumlah XP yang akan dijatuhkan vanilla sebagai orb (Player.getBaseExperienceReward).
        grave.xp = placed ? Math.min(player.experienceLevel * 7, 100) : 0;
        for (Snapshot s : snapshot) {
            String encoded = serialize(s.slot(), s.stack());
            if (encoded != null) grave.items.add(encoded);
        }

        if (!placed) {
            // Peti tidak bisa ditempatkan: jangan sentuh inventory/XP —
            // vanilla menjatuhkan semuanya seperti biasa. Record ini hanya
            // catatan (tidak bisa di-claim lewat peti).
            MchostCore.DATA.graves.add(grave);
            MchostCore.DATA.save();
            MchostCore.LOGGER.warn("[mchost-core] kuburan {} tidak bisa ditempatkan di {}/{},{},{} — item+XP jatuh seperti vanilla",
                    grave.ownerName, grave.dimension, grave.x, grave.y, grave.z);
            return false;
        }

        clearInventory(player);
        XP_CAPTURES.put(player.getUUID(), System.nanoTime());
        MchostCore.DATA.graves.add(grave);
        MchostCore.DATA.save();

        String msg = MchostCore.tr("[mchost] " + grave.ownerName + " died at (" + grave.x + ", " + grave.y + ", " + grave.z + ") — grave created! Open the chest (owner only): inventory, armor and XP return automatically.", "[mchost] " + grave.ownerName + " mati di (" + grave.x + ", " + grave.y + ", " + grave.z + ") — kuburan dibuat! Buka petinya (hanya pemilik): isi inventory, armor dan XP kembali otomatis.");
        MchostCore.LOGGER.info("[mchost-core] kuburan dibuat untuk {} di {}/{},{},{} ({} stack item, XP {})",
                grave.ownerName, grave.dimension, grave.x, grave.y, grave.z, grave.items.size(), grave.xp);
        level.getServer().getPlayerList().broadcastSystemMessage(Component.literal(msg), false);
        return true;
    }

    private static List<Snapshot> snapshot(ServerPlayer player) {
        List<Snapshot> out = new ArrayList<>();
        Inventory inv = player.getInventory();
        for (int i = 0; i < inv.getContainerSize(); i++) {
            ItemStack s = inv.getItem(i);
            if (!s.isEmpty()) out.add(new Snapshot(i, s.copy()));
        }
        return out;
    }

    private static void clearInventory(ServerPlayer player) {
        player.getInventory().clearContent();
    }

    /**
     * Pemilik membuka peti kuburan: semua isi kembali ke pemain.
     * Armor (termasuk offhand) terpasang otomatis bila slotnya kosong,
     * item lain masuk slot asal/inventory, sisanya jatuh di kaki pemain.
     * XP kuburan dikembalikan sekali. Peti dikosongkan.
     */
    static void claimGrave(ServerPlayer player, ServerLevel level, BlockPos pos, DataStore.Grave grave) {
        Inventory inv = player.getInventory();
        int equipped = 0;
        int toInventory = 0;
        int dropped = 0;

        for (String entry : grave.items) {
            Snapshot snap = deserialize(entry);
            if (snap == null || snap.stack().isEmpty()) continue;
            ItemStack stack = snap.stack();

            int armorSlot = containerSlotFor(player.getEquipmentSlotForItem(stack));
            if (armorSlot >= 0 && inv.getItem(armorSlot).isEmpty()) {
                inv.setItem(armorSlot, stack);
                equipped++;
                continue;
            }
            if (snap.slot() >= 0 && snap.slot() < inv.getContainerSize() && inv.getItem(snap.slot()).isEmpty()) {
                inv.setItem(snap.slot(), stack);
                toInventory++;
                continue;
            }
            inv.add(stack); // mengurangi count stack menjadi sisa yang tidak muat
            if (stack.isEmpty()) {
                toInventory++;
            } else {
                dropped++;
                ItemEntity drop = new ItemEntity(level, player.getX(), player.getY(), player.getZ(), stack);
                drop.setPickUpDelay(40); // 2 detik: tidak langsung terhisap balik
                level.addFreshEntity(drop);
            }
        }

        int xpBack = 0;
        if (!grave.xpRestored && grave.xp > 0) {
            player.giveExperiencePoints(grave.xp);
            xpBack = grave.xp;
            grave.xpRestored = true;
        }

        if (level.getBlockEntity(pos) instanceof ChestBlockEntity chest) {
            for (int i = 0; i < chest.getContainerSize(); i++) {
                chest.setItem(i, ItemStack.EMPTY);
            }
            chest.setChanged();
        }

        grave.claimed = true;
        MchostCore.DATA.graves.remove(grave);
        MchostCore.DATA.save();

        player.sendSystemMessage(Component.literal(MchostCore.tr(
                "[mchost] Your grave was opened: "
                        + equipped + " auto-equipped, " + toInventory + " moved to inventory"
                        + (dropped > 0 ? ", " + dropped + " did not fit and dropped at your feet" : "")
                        + (xpBack > 0 ? ", +" + xpBack + " XP restored" : "") + ".",
                "[mchost] Kuburanmu dibuka: "
                        + equipped + " terpasang otomatis, " + toInventory + " masuk inventory"
                        + (dropped > 0 ? ", " + dropped + " tidak muat dan jatuh di kakimu" : "")
                        + (xpBack > 0 ? ", +" + xpBack + " XP dipulihkan" : "") + ".")));
    }

    /** Slot container inventory untuk EquipmentSlot (atau -1 kalau bukan perlengkapan). */
    private static int containerSlotFor(EquipmentSlot slot) {
        return switch (slot) {
            case FEET -> 36;
            case LEGS -> 37;
            case CHEST -> 38;
            case HEAD -> 39;
            case OFFHAND -> 40;
            default -> -1;
        };
    }

    /**
     * Cari posisi peti, prioritas di titik mati itu sendiri:
     * kuburan versi lama meloncat ke permukaan permukaan tanah bila mati
     * di gua — pemain tidak menemukannya. Sekarang: tepat di posisi mati
     * bila bisa diganti (udara/cairan/rumput), lalu naik maks 16, lalu
     * turun maks 16, terakhir permukaan sebagai jalan keluar terakhir.
     */
    static BlockPos findGraveSpot(ServerLevel level, BlockPos death) {
        if (inBounds(level, death) && isReplaceable(level.getBlockState(death))) return death;
        for (int dy = 1; dy <= 16; dy++) {
            BlockPos up = death.above(dy);
            if (inBounds(level, up) && isReplaceable(level.getBlockState(up))) return up;
        }
        for (int dy = 1; dy <= 16; dy++) {
            BlockPos down = death.below(dy);
            if (inBounds(level, down) && isReplaceable(level.getBlockState(down))) return down;
        }
        int surface = level.getHeight(net.minecraft.world.level.levelgen.Heightmap.Types.MOTION_BLOCKING, death.getX(), death.getZ());
        BlockPos surf = new BlockPos(death.getX(), surface, death.getZ());
        if (inBounds(level, surf) && isReplaceable(level.getBlockState(surf))) return surf;
        return death;
    }

    private static boolean inBounds(ServerLevel level, BlockPos pos) {
        return pos.getY() >= level.getMinY() && pos.getY() < level.getMaxY();
    }

    /** Bisa ditimpa peti: udara, cairan, atau blok tak-occluding (rumput, bunga, dll). */
    private static boolean isReplaceable(net.minecraft.world.level.block.state.BlockState state) {
        return state.isAir() || !state.getFluidState().isEmpty() || !state.canOcclude();
    }

    private static boolean placeChest(ServerLevel level, BlockPos pos, List<ItemStack> stacks) {
        if (!level.setBlock(pos, Blocks.CHEST.defaultBlockState(), 3)) return false;
        if (!(level.getBlockEntity(pos) instanceof ChestBlockEntity chestEntity)) return false;
        int slot = 0;
        for (ItemStack stack : stacks) {
            if (slot >= chestEntity.getContainerSize()) break;
            // Salinan kedua: yang asli di inventory dikosongkan sesudah sukses,
            // yang di peti harus stack utuh yang berdiri sendiri.
            chestEntity.setItem(slot++, stack.copy());
        }
        chestEntity.setChanged();
        return true;
    }

    /** Penjaga peti kuburan: hanya pemilik yang boleh membuka; pemilik langsung menerima kembali isinya. */
    public static void registerUseBlockGuard() {
        UseBlockCallback.EVENT.register((player, level, hand, hit) -> {
            if (level.isClientSide()) return InteractionResult.PASS;
            BlockPos pos = hit.getBlockPos();
            DataStore.Grave grave = MchostCore.DATA.graveAt(level.dimension().identifier().toString(), pos.getX(), pos.getY(), pos.getZ());
            if (grave == null || grave.claimed) return InteractionResult.PASS;
            if (!grave.ownerUuid.equals(player.getUUID().toString())) {
                player.sendSystemMessage(Component.literal(MchostCore.tr("[mchost] This is " + grave.ownerName + "'s grave — only the owner may open it.", "[mchost] Ini kuburan " + grave.ownerName + " — hanya pemilik yang boleh membuka.")));
                return InteractionResult.FAIL;
            }
            if (grave.chestPlaced && level instanceof ServerLevel serverLevel && player instanceof ServerPlayer serverPlayer) {
                claimGrave(serverPlayer, serverLevel, pos, grave);
            }
            return InteractionResult.PASS;
        });
    }

    private static String serialize(int slot, ItemStack stack) {
        JsonElement el = ItemStack.CODEC.encodeStart(JsonOps.INSTANCE, stack)
                .resultOrPartial(e -> MchostCore.LOGGER.error("[mchost-core] gagal encode item: {}", e))
                .orElse(null);
        if (el == null) return null;
        JsonObject wrap = new JsonObject();
        wrap.addProperty("slot", slot);
        wrap.add("stack", el);
        return wrap.toString();
    }

    private static Snapshot deserialize(String entry) {
        try {
            JsonElement root = JsonParser.parseString(entry);
            if (!root.isJsonObject()) return null;
            JsonObject obj = root.getAsJsonObject();
            int slot = obj.has("slot") ? obj.get("slot").getAsInt() : -1;
            JsonElement stackEl = obj.has("stack") ? obj.get("stack") : obj;
            ItemStack stack = ItemStack.CODEC.parse(JsonOps.INSTANCE, stackEl)
                    .resultOrPartial(e -> MchostCore.LOGGER.error("[mchost-core] gagal decode item grave: {}", e))
                    .orElse(ItemStack.EMPTY);
            return new Snapshot(slot, stack);
        } catch (Exception e) {
            MchostCore.LOGGER.error("[mchost-core] gagal membaca item grave: {}", e.getMessage());
            return null;
        }
    }
}
