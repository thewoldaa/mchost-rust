package com.mchost.core;

import net.fabricmc.api.ModInitializer;
import net.fabricmc.fabric.api.command.v2.CommandRegistrationCallback;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerLifecycleEvents;
import net.fabricmc.fabric.api.event.lifecycle.v1.ServerTickEvents;
import net.minecraft.world.level.storage.LevelResource;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

import java.util.ArrayDeque;
import java.util.Deque;

/**
 * mchost-core: mod server-only untuk host mchost.
 * Fitur beta 0.0.01: /home, kuburan saat mati, meter TPS.
 * Anti-xray ada di {@link AntiXray} (lihat catatan di sana soal statusnya).
 */
public final class MchostCore implements ModInitializer {
    public static final String MOD_ID = "mchost-core";
    public static final Logger LOGGER = LoggerFactory.getLogger(MOD_ID);
    public static final DataStore DATA = new DataStore();
    public static final AntiXray ANTIXRAY = new AntiXray();

    // Meter TPS sederhana: durasi 120 tick terakhir (nanosecond).
    private static final Deque<Long> TICK_NANOS = new ArrayDeque<>();
    private static long lastTickStart = 0L;

    /** Rata-rata tick-time (ms) dari sampel terakhir; null kalau belum ada. */
    public static Double recentMspt() {
        synchronized (TICK_NANOS) {
            if (TICK_NANOS.isEmpty()) return null;
            long sum = 0;
            for (long v : TICK_NANOS) sum += v;
            return sum / 1_000_000.0 / TICK_NANOS.size();
        }
    }

    public static double recentTps() {
        Double mspt = recentMspt();
        if (mspt == null || mspt == 0) return 20.0;
        return Math.min(20.0, 1000.0 / mspt);
    }

    @Override
    public void onInitialize() {
        ServerLifecycleEvents.SERVER_STARTED.register(server -> {
            DATA.load(server.getWorldPath(LevelResource.ROOT));
            ANTIXRAY.load(server.getWorldPath(LevelResource.ROOT));
            LOGGER.info("[mchost-core] dimuat: {} home tercatat, {} kuburan aktif, anti-xray {}",
                    countHomes(), DATA.graves.size(), ANTIXRAY.isEnabled() ? "AKTIF" : "nonaktif");
            GraveManager.registerUseBlockGuard();
        });
        ServerLifecycleEvents.SERVER_STOPPING.register(server -> DATA.save());
        ServerTickEvents.START_SERVER_TICK.register(server -> lastTickStart = System.nanoTime());
        ServerTickEvents.END_SERVER_TICK.register(server -> {
            if (lastTickStart != 0L) {
                synchronized (TICK_NANOS) {
                    TICK_NANOS.addLast(System.nanoTime() - lastTickStart);
                    while (TICK_NANOS.size() > 120) TICK_NANOS.removeFirst();
                }
                lastTickStart = 0L;
            }
        });
        CommandRegistrationCallback.EVENT.register((dispatcher, registryAccess, environment) -> {
            HomeCommands.register(dispatcher);
        });
        LOGGER.info("[mchost-core] beta 0.0.01 terdaftar");
    }

    private static int countHomes() {
        int n = 0;
        for (var perPlayer : DATA.homes.values()) n += perPlayer.size();
        return n;
    }
}
