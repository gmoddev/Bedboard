package com.qck.bedboard;

import java.awt.image.BufferedImage;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.network.NetworkPlayerInfo;
import net.minecraft.client.renderer.ThreadDownloadImageData;
import net.minecraft.client.renderer.texture.ITextureObject;
import net.minecraft.util.ResourceLocation;

/** Reuse the same client texture as Tab. No account or skin service is queried by the companion. */
final class Faces {
    private final Map<String, String> Cache = new HashMap<>();
    private Field Pixels;
    private boolean Unsupported;
    private static final String Hex = "0123456789abcdef";

    void Clear() { Cache.clear(); }

    String Read(Minecraft Client, NetworkPlayerInfo Info) {
        if (Unsupported) return "";
        try {
            ResourceLocation Location = Info.func_178837_g();
            if (!Info.func_178856_e()) return "";
            String Key = Location.toString();
            String Existing = Cache.get(Key);
            if (Existing != null) return Existing;
            ITextureObject Texture = Client.func_110434_K().func_110581_b(Location);
            if (!(Texture instanceof ThreadDownloadImageData)) return "";
            if (Pixels == null) {
                // No accessor exists in vanilla 1.8.9. Limit reflection to the decoded
                // bitmap in the known vanilla class, independent of field mapping.
                for (Field Candidate : ThreadDownloadImageData.class.getDeclaredFields()) {
                    if (Candidate.getType() == BufferedImage.class && !Modifier.isStatic(Candidate.getModifiers())) {
                        Pixels = Candidate;
                        Pixels.setAccessible(true);
                        break;
                    }
                }
                if (Pixels == null) { Unsupported = true; return ""; }
            }
            String Face = Crop((BufferedImage) Pixels.get(Texture));
            if (!Face.isEmpty() && Cache.size() < Round.Limit) Cache.put(Key, Face);
            return Face;
        } catch (IllegalAccessException | RuntimeException | LinkageError Unavailable) {
            Unsupported = true;
            return "";
        }
    }

    static String Crop(BufferedImage Image) {
        if (Image == null || Image.getWidth() < 64 || Image.getWidth() % 64 != 0) return "";
        int Scale = Image.getWidth() / 64;
        if (Image.getHeight() < 32 * Scale) return "";
        StringBuilder Head = new StringBuilder(384);
        for (int Y = 8; Y < 16; Y++) {
            for (int X = 8; X < 16; X++) {
                int U = X * Scale + Scale / 2;
                int V = Y * Scale + Scale / 2;
                int Face = Image.getRGB(U, V);
                int Hat = Image.getRGB(U + 32 * Scale, V);
                int Alpha = Hat >>> 24;
                for (int Shift = 16; Shift >= 0; Shift -= 8) {
                    int Part = (((Face >>> Shift) & 255) * (255 - Alpha)
                            + ((Hat >>> Shift) & 255) * Alpha + 127) / 255;
                    Head.append(Hex.charAt(Part >>> 4)).append(Hex.charAt(Part & 15));
                }
            }
        }
        return Head.toString();
    }
}
