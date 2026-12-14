package com.mchost.core;

import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.LevelChunkSection;
import net.minecraft.world.level.levelgen.Heightmap;

/**
 * Obfuscation anti-xray v2 untuk satu section chunk, bekerja pada SALINAN
 * section (dunia asli tidak berubah).
 *
 * Aturan v2 (menggantikan aturan paparan-tetangga v1 yang terasa "tidak
 * bekerja" karena ore di dinding gua selalu dianggap terlihat):
 * ore terdaftar yang berada DI BAWAH permukaan (heightmap
 * MOTION_BLOCKING_NO_LEAVES) selalu disembunyikan di paket yang dikirim
 * ke pemain — termasuk yang menempel di gua. Ore di/di atas permukaan
 * tetap terlihat normal. Saat pemain menambang blok di sebelah ore yang
 * tersembunyi, {@code BlockRevealMixin} mengirim ulang state asli ore
 * itu, jadi ore muncul tepat saat ruang di sebelahnya dibuka.
 */
public final class AntiXrayObfuscator {
    private AntiXrayObfuscator() {
    }

    public static boolean isHiddenOreState(BlockState state) {
        return MchostCore.ANTIXRAY.isHiddenBlock(state.getBlock());
    }

    public static LevelChunkSection obfuscate(LevelChunkSection section, LevelChunk chunk, int sectionIndex) {
        if (!MchostCore.ANTIXRAY.isEnabled()
                || !section.maybeHas(state -> MchostCore.ANTIXRAY.isHiddenBlock(state.getBlock()))) {
            return section;
        }
        LevelChunkSection copy = section.copy();
        int baseX = chunk.getPos().x() * 16;
        int baseZ = chunk.getPos().z() * 16;
        int baseY = SectionPos.sectionToBlockCoord(chunk.getSectionYFromSectionIndex(sectionIndex));

        for (int x = 0; x < 16; x++) {
            for (int z = 0; z < 16; z++) {
                int surface = chunk.getHeight(Heightmap.Types.MOTION_BLOCKING_NO_LEAVES, baseX + x, baseZ + z);
                for (int y = 0; y < 16; y++) {
                    int wy = baseY + y;
                    if (wy >= surface) continue; // di permukaan ke atas: terlihat normal
                    BlockState state = section.getBlockState(x, y, z);
                    if (!isHiddenOreState(state)) continue;
                    copy.setBlockState(x, y, z, coverState(blockId(state), wy));
                }
            }
        }
        return copy;
    }

    private static String blockId(BlockState state) {
        return BuiltInRegistries.BLOCK.getKey(state.getBlock()).toString();
    }

    private static BlockState coverState(String oreId, int y) {
        return switch (AntiXray.coverFor(oreId, y)) {
            case "minecraft:deepslate" -> Blocks.DEEPSLATE.defaultBlockState();
            case "minecraft:netherrack" -> Blocks.NETHERRACK.defaultBlockState();
            default -> Blocks.STONE.defaultBlockState();
        };
    }

    /** Dipakai BlockRevealMixin untuk posisi tetangga tanpa alokasi berlebih. */
    public static BlockPos neighbor(BlockPos pos, int dx, int dy, int dz) {
        return new BlockPos(pos.getX() + dx, pos.getY() + dy, pos.getZ() + dz);
    }
}
