package com.mchost.core;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.world.level.block.Block;

import java.io.Reader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashSet;
import java.util.Set;

/**
 * Konfigurasi anti-xray. Obfuscation paket chunk-nya diimplementasikan di
 * {@link AntiXrayObfuscator} + mixin {@code AntiXrayChunkMixin}, dengan
 * target yang terverifikasi dari sumber 26.1.2 hasil genSources
 * ({@code ClientboundLevelChunkPacketData.extractChunkData} dan
 * {@code LevelChunkSection.copy()}). File ini hanya menyimpan konfigurasi:
 * daftar ore yang disembunyikan dan block penutupnya berdasarkan Y.
 */
public final class AntiXray {
    private boolean enabled = true;
    private final Set<String> hiddenOres = new HashSet<>(Set.of(
            "minecraft:diamond_ore",
            "minecraft:deepslate_diamond_ore",
            "minecraft:emerald_ore",
            "minecraft:deepslate_emerald_ore",
            "minecraft:gold_ore",
            "minecraft:deepslate_gold_ore",
            "minecraft:iron_ore",
            "minecraft:deepslate_iron_ore",
            "minecraft:ancient_debris",
            "minecraft:nether_gold_ore"
    ));
    /** Objek Block hasil resolve id di atas (cek cepat tanpa lookup registry per blok). */
    private final Set<Block> hiddenBlocks = new HashSet<>();

    public AntiXray() {
        resolveHiddenBlocks();
    }

    private void resolveHiddenBlocks() {
        hiddenBlocks.clear();
        for (String id : hiddenOres) {
            try {
                Identifier loc = Identifier.parse(id);
                BuiltInRegistries.BLOCK.getOptional(loc).ifPresent(block -> hiddenBlocks.add(block));
            } catch (Exception e) {
                MchostCore.LOGGER.warn("[mchost-core] id ore anti-xray tidak valid: {}", id);
            }
        }
    }

    public synchronized void load(Path worldDir) {
        Path cfg = worldDir.resolve("mchost-antixray.json");
        if (!Files.exists(cfg)) return;
        try (Reader r = Files.newBufferedReader(cfg, StandardCharsets.UTF_8)) {
            JsonElement root = JsonParser.parseReader(r);
            if (root.isJsonObject()) {
                JsonObject o = root.getAsJsonObject();
                if (o.has("enabled")) enabled = o.get("enabled").getAsBoolean();
                if (o.has("ores") && o.get("ores").isJsonArray()) {
                    hiddenOres.clear();
                    o.getAsJsonArray("ores").forEach(e -> hiddenOres.add(e.getAsString()));
                }
            }
        } catch (Exception e) {
            MchostCore.LOGGER.error("[mchost-core] gagal membaca mchost-antixray.json, pakai default", e);
        }
        resolveHiddenBlocks();
    }

    public boolean isHiddenBlock(Block block) {
        return enabled && hiddenBlocks.contains(block);
    }

    public boolean isEnabled() {
        return enabled;
    }

    public boolean isHiddenOre(String blockId) {
        return enabled && hiddenOres.contains(blockId);
    }

    /** Block pengganti permukaan: deepslate di kedalaman, stone di atasnya. */
    public static String coverFor(String oreId, int y) {
        if (oreId.contains("deepslate") || y < 0) return "minecraft:deepslate";
        if (oreId.equals("minecraft:ancient_debris")) return "minecraft:netherrack";
        return "minecraft:stone";
    }
}
