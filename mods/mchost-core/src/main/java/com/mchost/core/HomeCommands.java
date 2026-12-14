package com.mchost.core;

import com.mojang.brigadier.CommandDispatcher;
import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.context.CommandContext;
import com.mojang.brigadier.exceptions.CommandSyntaxException;
import net.minecraft.commands.CommandSourceStack;
import net.minecraft.commands.Commands;
import net.minecraft.core.registries.Registries;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.ResourceKey;
import net.minecraft.resources.Identifier;
import net.minecraft.server.level.ServerPlayer;
import net.minecraft.world.level.Level;

import java.util.Map;

/**
 * Perintah pemain: /sethome, /home, /delhome, /homes, dan info /mchost.
 * Semua pesan dalam Bahasa Indonesia supaya pemain awam langsung paham.
 */
public final class HomeCommands {
    private HomeCommands() {
    }

    public static void register(CommandDispatcher<CommandSourceStack> dispatcher) {
        dispatcher.register(Commands.literal("sethome")
                .executes(ctx -> setHome(ctx, "home"))
                .then(Commands.argument("name", StringArgumentType.string())
                        .executes(ctx -> setHome(ctx, StringArgumentType.getString(ctx, "name")))));

        dispatcher.register(Commands.literal("home")
                .executes(ctx -> goHome(ctx, "home"))
                .then(Commands.argument("name", StringArgumentType.string())
                        .executes(ctx -> goHome(ctx, StringArgumentType.getString(ctx, "name")))));

        dispatcher.register(Commands.literal("delhome")
                .then(Commands.argument("name", StringArgumentType.string())
                        .executes(ctx -> delHome(ctx, StringArgumentType.getString(ctx, "name")))));

        dispatcher.register(Commands.literal("homes")
                .executes(HomeCommands::listHomes));

        dispatcher.register(Commands.literal("mchost")
                .executes(HomeCommands::help)
                .then(Commands.literal("help").executes(HomeCommands::help))
                .then(Commands.literal("graves").executes(HomeCommands::listGraves))
                .then(Commands.literal("perf").executes(HomeCommands::perf)));
    }

    private static ServerPlayer player(CommandContext<CommandSourceStack> ctx) throws CommandSyntaxException {
        return ctx.getSource().getPlayerOrException();
    }

    private static void ok(CommandSourceStack source, String msg) {
        source.sendSuccess(() -> Component.literal(msg), false);
    }

    private static void fail(CommandSourceStack source, String msg) {
        source.sendFailure(Component.literal(msg));
    }

    private static int setHome(CommandContext<CommandSourceStack> ctx, String name) throws CommandSyntaxException {
        ServerPlayer player = player(ctx);
        DataStore.Home home = new DataStore.Home();
        home.dimension = player.level().dimension().identifier().toString();
        home.x = player.getX();
        home.y = player.getY();
        home.z = player.getZ();
        home.yaw = player.getYRot();
        home.pitch = player.getXRot();
        MchostCore.DATA.homesOf(player.getUUID()).put(name, home);
        MchostCore.DATA.save();
        ok(ctx.getSource(), "[mchost] Home '" + name + "' disimpan di " + fmtPos(home.x, home.y, home.z) + ". Pakai /home " + name);
        return 1;
    }

    private static int goHome(CommandContext<CommandSourceStack> ctx, String name) throws CommandSyntaxException {
        ServerPlayer player = player(ctx);
        Map<String, DataStore.Home> homes = MchostCore.DATA.homesOf(player.getUUID());
        DataStore.Home home = homes.get(name);
        String usedName = name;
        if (home == null) {
            // /home tanpa nama yang cocok: jangan hanya gagal — pakai satu-satunya
            // home yang ada, atau daftar semua home yang dimiliki pemain.
            if ("home".equals(name) && homes.size() == 1) {
                Map.Entry<String, DataStore.Home> only = homes.entrySet().iterator().next();
                usedName = only.getKey();
                home = only.getValue();
                ok(ctx.getSource(), "[mchost] Home default belum ada — teleport ke satu-satunya home kamu: '" + usedName + "'.");
            } else if ("home".equals(name) && homes.size() > 1) {
                fail(ctx.getSource(), "[mchost] Belum ada home default. Home kamu: " + String.join(", ", homes.keySet()) + " — pakai /home <nama> (daftar lengkap: /homes).");
                return 0;
            } else {
                fail(ctx.getSource(), "[mchost] Home '" + name + "' belum ada. Buat dengan /sethome " + name);
                return 0;
            }
        }
        // Signature terverifikasi dari sumber 26.1.2 (ServerPlayer.teleportTo).
        ResourceKey<Level> dim = ResourceKey.create(Registries.DIMENSION, Identifier.parse(home.dimension));
        var level = player.level().getServer().getLevel(dim);
        if (level == null) {
            fail(ctx.getSource(), "[mchost] Dimensi home tidak ditemukan: " + home.dimension);
            return 0;
        }
        player.teleportTo(level, home.x, home.y, home.z, java.util.Set.of(), home.yaw, home.pitch, false);
        return 1;
    }

    private static int delHome(CommandContext<CommandSourceStack> ctx, String name) throws CommandSyntaxException {
        ServerPlayer player = player(ctx);
        if (MchostCore.DATA.homesOf(player.getUUID()).remove(name) == null) {
            fail(ctx.getSource(), "[mchost] Home '" + name + "' tidak ada.");
            return 0;
        }
        MchostCore.DATA.save();
        ok(ctx.getSource(), "[mchost] Home '" + name + "' dihapus.");
        return 1;
    }

    private static int listHomes(CommandContext<CommandSourceStack> ctx) throws CommandSyntaxException {
        ServerPlayer player = player(ctx);
        Map<String, DataStore.Home> homes = MchostCore.DATA.homesOf(player.getUUID());
        if (homes.isEmpty()) {
            ok(ctx.getSource(), "[mchost] Belum ada home. Pakai /sethome <nama> untuk membuat.");
            return 1;
        }
        StringBuilder sb = new StringBuilder("[mchost] Home kamu:");
        for (Map.Entry<String, DataStore.Home> e : homes.entrySet()) {
            DataStore.Home h = e.getValue();
            sb.append("\n  ").append(e.getKey()).append(" @ ").append(fmtPos(h.x, h.y, h.z)).append(" (").append(h.dimension).append(")");
        }
        ok(ctx.getSource(), sb.toString());
        return 1;
    }

    private static int listGraves(CommandContext<CommandSourceStack> ctx) throws CommandSyntaxException {
        ServerPlayer player = player(ctx);
        StringBuilder sb = new StringBuilder();
        for (DataStore.Grave g : MchostCore.DATA.graves) {
            if (g.ownerUuid.equals(player.getUUID().toString())) {
                sb.append("\n  kuburan @ ").append(g.x).append(", ").append(g.y).append(", ").append(g.z)
                        .append(" (").append(g.dimension).append(") — ").append(g.items.size()).append(" stack item")
                        .append(g.xp > 0 ? ", +" + g.xp + " XP" : "")
                        .append(g.chestPlaced ? " — buka peti untuk mengambil kembali semuanya" : " [peti gagal ditempatkan; item jatuh seperti biasa saat mati]");
            }
        }
        if (sb.isEmpty()) {
            ok(ctx.getSource(), "[mchost] Kamu belum punya kuburan aktif.");
        } else {
            ok(ctx.getSource(), "[mchost] Kuburan aktifmu:" + sb);
        }
        return 1;
    }

    private static int perf(CommandContext<CommandSourceStack> ctx) {
        Double mspt = MchostCore.recentMspt();
        String text = mspt == null
                ? "[mchost] Belum ada sampel tick."
                : String.format("[mchost] TPS %.1f | MSPT %.1f ms (target < 50 ms; di atas itu mulai terasa patah-patah)", MchostCore.recentTps(), mspt);
        ok(ctx.getSource(), text);
        return 1;
    }

    private static int help(CommandContext<CommandSourceStack> ctx) {
        ok(ctx.getSource(), "[mchost] Perintah: /sethome [nama], /home [nama], /delhome <nama>, /homes, "
                + "/mchost graves (kuburanmu), /mchost perf (TPS/MSPT). Saat mati, barangmu masuk peti kuburan di lokasi kematian.");
        return 1;
    }

    private static String fmtPos(double x, double y, double z) {
        return String.format("%d, %d, %d", (int) Math.floor(x), (int) Math.floor(y), (int) Math.floor(z));
    }
}
