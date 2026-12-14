package com.mchost.core;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;

import java.io.IOException;
import java.io.Reader;
import java.io.Writer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.UUID;

/**
 * Penyimpanan sederhana file JSON di folder world: {@code mchost-data.json}.
 * Sengaja pakai Gson bawaan Minecraft supaya tidak ada dependensi baru dan
 * file-nya bisa dibaca/diedit manual operator (SSH-friendly).
 */
public final class DataStore {
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();

    public static final class Home {
        public String dimension;
        public double x;
        public double y;
        public double z;
        public float yaw;
        public float pitch;
    }

    public static final class Grave {
        public String id;
        public String ownerUuid;
        public String ownerName;
        public String dimension;
        public int x;
        public int y;
        public int z;
        public int xp;
        public boolean xpRestored;
        public boolean claimed;
        public boolean chestPlaced;
        /**
         * Satu string JSON per stack: {"slot": <slot container asal>,
         * "stack": <ItemStack codec JSON>}. Format lama (stack polos tanpa
         * slot) tetap terbaca sebagai slot -1.
         */
        public List<String> items = new ArrayList<>();
    }

    /** uuid -> (nama home -> Home). */
    public final Map<UUID, Map<String, Home>> homes = new LinkedHashMap<>();
    public final List<Grave> graves = new ArrayList<>();

    private Path file;

    public synchronized void load(Path worldDir) {
        this.file = worldDir.resolve("mchost-data.json");
        homes.clear();
        graves.clear();
        if (!Files.exists(file)) {
            return;
        }
        try (Reader reader = Files.newBufferedReader(file, StandardCharsets.UTF_8)) {
            JsonElement root = com.google.gson.JsonParser.parseReader(reader);
            if (!root.isJsonObject()) return;
            JsonObject obj = root.getAsJsonObject();
            if (obj.has("homes") && obj.get("homes").isJsonObject()) {
                for (Map.Entry<String, JsonElement> e : obj.getAsJsonObject("homes").entrySet()) {
                    UUID uuid = UUID.fromString(e.getKey());
                    Map<String, Home> perPlayer = new LinkedHashMap<>();
                    if (e.getValue().isJsonObject()) {
                        for (Map.Entry<String, JsonElement> h : e.getValue().getAsJsonObject().entrySet()) {
                            perPlayer.put(h.getKey(), GSON.fromJson(h.getValue(), Home.class));
                        }
                    }
                    homes.put(uuid, perPlayer);
                }
            }
            if (obj.has("graves") && obj.get("graves").isJsonArray()) {
                for (JsonElement g : obj.getAsJsonArray("graves")) {
                    Grave grave = GSON.fromJson(g, Grave.class);
                    if (grave.items == null) grave.items = new ArrayList<>();
                    graves.add(grave);
                }
            }
        } catch (Exception e) {
            MchostCore.LOGGER.error("Gagal membaca mchost-data.json, mulai dengan data kosong", e);
        }
    }

    public synchronized void save() {
        if (file == null) return;
        JsonObject obj = new JsonObject();
        JsonObject homesObj = new JsonObject();
        for (Map.Entry<UUID, Map<String, Home>> e : homes.entrySet()) {
            JsonObject perPlayer = new JsonObject();
            for (Map.Entry<String, Home> h : e.getValue().entrySet()) {
                perPlayer.add(h.getKey(), GSON.toJsonTree(h.getValue()));
            }
            homesObj.add(e.getKey().toString(), perPlayer);
        }
        obj.add("homes", homesObj);
        JsonArray gravesArr = new JsonArray();
        for (Grave g : graves) {
            gravesArr.add(GSON.toJsonTree(g));
        }
        obj.add("graves", gravesArr);
        try (Writer writer = Files.newBufferedWriter(file, StandardCharsets.UTF_8)) {
            GSON.toJson(obj, writer);
        } catch (IOException e) {
            MchostCore.LOGGER.error("Gagal menulis mchost-data.json", e);
        }
    }

    public Map<String, Home> homesOf(UUID uuid) {
        return homes.computeIfAbsent(uuid, k -> new LinkedHashMap<>());
    }

    public Grave graveAt(String dimension, int x, int y, int z) {
        for (Grave g : graves) {
            if (g.dimension.equals(dimension) && g.x == x && g.y == y && g.z == z) {
                return g;
            }
        }
        return null;
    }
}
