package com.mchost.core;

import net.minecraft.core.BlockPos;
import net.minecraft.core.SectionPos;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.world.level.block.Blocks;
import net.minecraft.world.level.block.state.BlockState;
import net.minecraft.world.level.chunk.LevelChunk;
import net.minecraft.world.level.chunk.LevelChunkSection;

/**
 * Obfuscation anti-xray untuk satu section chunk, bekerja pada SALINAN
 * section (dunia asli tidak berubah): ore terdaftar yang tidak terpapar
 * blok transparan/udara di keenam sisinya diganti block penutup
 * (stone/deepslate/netherrack) hanya di data yang dikirim ke pemain.
 *
 * Batasan beta yang disengaja:
 * - Ore di tepi chunk (x/z lokal 0 atau 15) diperlakukan terlihat dan
 *   tidak pernah disembunyikan — tetangga di chunk sebelah tidak dibaca.
 * - Paparan dihitung dari state asli chunk yang sama, termasuk section
 *   di atas/bawahnya untuk koordinat Y di tepi section.
 */
public final class AntiXrayObfuscator {
    private AntiXrayObfuscator() {
    }

    public static LevelChunkSection obfuscate(LevelChunkSection section, LevelChunk chunk, int sectionIndex) {
        if (!MchostCore.ANTIXRAY.isEnabled()
                || !section.maybeHas(state -> MchostCore.ANTIXRAY.isHiddenOre(blockId(state)))) {
            return section;
        }
        LevelChunkSection copy = section.copy();
        int baseX = chunk.getPos().x() * 16;
        int baseZ = chunk.getPos().z() * 16;
        int baseY = SectionPos.sectionToBlockCoord(chunk.getSectionYFromSectionIndex(sectionIndex));
        BlockPos.MutableBlockPos cursor = new BlockPos.MutableBlockPos();

        for (int x = 0; x < 16; x++) {
            for (int y = 0; y < 16; y++) {
                for (int z = 0; z < 16; z++) {
                    BlockState state = section.getBlockState(x, y, z);
                    String id = blockId(state);
                    if (!MchostCore.ANTIXRAY.isHiddenOre(id)) continue;
                    int wx = baseX + x;
                    int wy = baseY + y;
                    int wz = baseZ + z;
                    if (isExposed(section, chunk, x, y, z, wx, wy, wz, cursor)) continue;
                    copy.setBlockState(x, y, z, coverState(id, wy));
                }
            }
        }
        return copy;
    }

    private static boolean isExposed(LevelChunkSection section, LevelChunk chunk,
                                     int x, int y, int z, int wx, int wy, int wz,
                                     BlockPos.MutableBlockPos cursor) {
        // Tetangga horizontal di luar chunk: anggap terlihat (aman).
        if (x == 0 || x == 15 || z == 0 || z == 15) return true;
        // Tetangga dalam section.
        if (isSeeThrough(section.getBlockState(x - 1, y, z))) return true;
        if (isSeeThrough(section.getBlockState(x + 1, y, z))) return true;
        if (isSeeThrough(section.getBlockState(x, y, z - 1))) return true;
        if (isSeeThrough(section.getBlockState(x, y, z + 1))) return true;
        // Tetangga vertikal: dalam section, atau section tetangga via chunk.
        if (y > 0 && isSeeThrough(section.getBlockState(x, y - 1, z))) return true;
        if (y < 15 && isSeeThrough(section.getBlockState(x, y + 1, z))) return true;
        if (y == 0 && isSeeThrough(chunk.getBlockState(cursor.set(wx, wy - 1, wz)))) return true;
        if (y == 15 && isSeeThrough(chunk.getBlockState(cursor.set(wx, wy + 1, wz)))) return true;
        return false;
    }

    private static boolean isSeeThrough(BlockState state) {
        return state.isAir() || !state.canOcclude();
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
}
