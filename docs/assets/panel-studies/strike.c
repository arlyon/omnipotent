// Host-only rasterizer for the Allo studies. Shape at fractional advances,
// then snap origins to the selected sampling grid before compositing masks.
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_MULTIPLE_MASTERS_H
#include <hb-ft.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int strike(const char *path, const char *text, unsigned char *mask, int width, int height,
           int baseline, int pixels, int weight, int roundness, int optical, int hint, int tracking,
           int kern, int tnum) {
    const int flags[] = {FT_LOAD_DEFAULT, FT_LOAD_NO_HINTING,
                         FT_LOAD_FORCE_AUTOHINT | FT_LOAD_TARGET_LIGHT,
                         FT_LOAD_FORCE_AUTOHINT | FT_LOAD_TARGET_NORMAL,
                         FT_LOAD_FORCE_AUTOHINT | FT_LOAD_TARGET_MONO};
    FT_Library lib;
    FT_Face face;
    if (FT_Init_FreeType(&lib))
        return -1;
    if (FT_New_Face(lib, path, 0, &face)) {
        FT_Done_FreeType(lib);
        return -1;
    }
    int status = -1;
    FT_Fixed axes[] = {optical << 16, weight << 16, roundness << 16};
    if (FT_Set_Var_Design_Coordinates(face, 3, axes) || FT_Set_Pixel_Sizes(face, 0, pixels))
        goto done;
    hb_font_t *font = hb_ft_font_create_referenced(face);
    hb_ft_font_set_load_flags(font, FT_LOAD_NO_HINTING);
    hb_buffer_t *buf = hb_buffer_create();
    hb_buffer_add_utf8(buf, text, -1, 0, -1);
    hb_buffer_guess_segment_properties(buf);
    hb_feature_t features[2];
    hb_feature_from_string(kern ? "kern" : "-kern", -1, &features[0]);
    hb_feature_from_string(tnum ? "tnum" : "-tnum", -1, &features[1]);
    hb_shape(font, buf, features, 2);
    unsigned count;
    hb_glyph_info_t *info = hb_buffer_get_glyph_infos(buf, &count);
    hb_glyph_position_t *pos = hb_buffer_get_glyph_positions(buf, &count);
    int pen = 0;
    status = 0;
    for (unsigned i = 0; i < count; i++) {
        FT_GlyphSlot g = face->glyph;
        if (FT_Load_Glyph(face, info[i].codepoint, flags[hint]) ||
            FT_Render_Glyph(g, hint == 4 ? FT_RENDER_MODE_MONO : FT_RENDER_MODE_NORMAL)) {
            status = -1;
            break;
        }
        if (!info[i].codepoint)
            status |= 2;
        FT_Bitmap bm = g->bitmap;
        int left = ((pen + pos[i].x_offset + 32) >> 6) + g->bitmap_left;
        int top = baseline - g->bitmap_top - ((pos[i].y_offset + 32) >> 6);
        for (unsigned y = 0; y < bm.rows; y++) {
            const unsigned char *row = bm.buffer + (int)y * bm.pitch;
            for (unsigned x = 0; x < bm.width; x++) {
                int v = hint == 4 ? ((row[x / 8] & (128 >> (x % 8))) ? 255 : 0) : row[x];
                if (!v)
                    continue;
                int u = left + (int)x, b = top + (int)y;
                if (u < 0 || u >= width || b < 0 || b >= height) {
                    status |= 1;
                    continue;
                }
                unsigned char *p = &mask[b * width + u];
                if (v > *p)
                    *p = v;
            }
        }
        pen += pos[i].x_advance + tracking;
    }
    hb_buffer_destroy(buf);
    hb_font_destroy(font);
done:
    FT_Done_Face(face);
    FT_Done_FreeType(lib);
    return status;
}

// Compact monochrome ASCII strikes for the device. Each strike starts with
// 96 little-endian offsets: 95 glyphs followed by the sorted kerning pairs.
static void word(unsigned n) {
    putchar(n & 255);
    putchar((n >> 8) & 255);
}

static int atlas(const char *path, int size, int weight, int roundness) {
    FT_Library lib;
    FT_Face face;
    if (FT_Init_FreeType(&lib) || FT_New_Face(lib, path, 0, &face))
        return 1;
    FT_Fixed axes[] = {size << 16, weight << 16, roundness << 16};
    if (FT_Set_Var_Design_Coordinates(face, 3, axes) || FT_Set_Pixel_Sizes(face, 0, size))
        return 1;
    hb_font_t *font = hb_ft_font_create_referenced(face);
    hb_ft_font_set_load_flags(font, FT_LOAD_NO_HINTING);
    hb_buffer_t *buf = hb_buffer_create();
    hb_feature_t features[2];
    hb_feature_from_string("tnum", -1, &features[0]);
    hb_feature_from_string("-liga", -1, &features[1]);
    int advances[95];
    unsigned offsets[96], length = 0;
    unsigned char data[65536];
    for (int i = 0; i < 95; ++i) {
        hb_buffer_reset(buf);
        hb_buffer_add_utf8(buf, (char[]){32 + i}, 1, 0, 1);
        hb_buffer_guess_segment_properties(buf);
        hb_shape(font, buf, features, 2);
        unsigned id = hb_buffer_get_glyph_infos(buf, NULL)[0].codepoint;
        int advance = advances[i] = hb_buffer_get_glyph_positions(buf, NULL)[0].x_advance;
        if (!id || FT_Load_Glyph(face, id, FT_LOAD_FORCE_AUTOHINT | FT_LOAD_TARGET_MONO) ||
            FT_Render_Glyph(face->glyph, FT_RENDER_MODE_MONO))
            return 1;
        FT_GlyphSlot g = face->glyph;
        unsigned stride = (g->bitmap.width + 7) / 8;
        if (length + 6 + stride * g->bitmap.rows >= sizeof data)
            return 1;
        offsets[i] = 192 + length;
        data[length++] = advance;
        data[length++] = advance >> 8;
        data[length++] = g->bitmap_left;
        data[length++] = g->bitmap_top;
        data[length++] = g->bitmap.rows;
        data[length++] = stride;
        for (unsigned y = 0; y < g->bitmap.rows; ++y)
            for (unsigned x = 0; x < stride; ++x)
                data[length++] = g->bitmap.buffer[y * g->bitmap.pitch + x];
    }
    offsets[95] = 192 + length;
    if (offsets[95] > 65535)
        return 1;
    for (int i = 0; i < 96; ++i)
        word(offsets[i]);
    fwrite(data, 1, length, stdout);
    for (int a = 0; a < 95; ++a)
        for (int b = 0; b < 95; ++b) {
            hb_buffer_reset(buf);
            hb_buffer_add_utf8(buf, (char[]){32 + a, 32 + b}, 2, 0, 2);
            hb_buffer_guess_segment_properties(buf);
            hb_shape(font, buf, features, 2);
            if (hb_buffer_get_length(buf) != 2)
                continue;
            int delta = hb_buffer_get_glyph_positions(buf, NULL)[0].x_advance - advances[a];
            if (delta) {
                putchar(a);
                putchar(b);
                word(delta);
            }
        }
    hb_buffer_destroy(buf);
    hb_font_destroy(font);
    FT_Done_Face(face);
    FT_Done_FreeType(lib);
    return ferror(stdout) != 0;
}

// The Rust preview exporter consumes only monochrome glyph coverage, never
// a composed frame. Use the same hinting and positioning as the type lab.
int main(int argc, char **argv) {
    if (argc != 6)
        return 1;
    unsigned char mask[64][296] = {0};
    int size = atoi(argv[3]);
    if (size < 10 || size > 48)
        return 1;
    if (!strcmp(argv[2], "--atlas"))
        return atlas(argv[1], size, atoi(argv[4]), atoi(argv[5]));
    int status = strike(argv[1], argv[2], &mask[0][0], 296, 64, 48, size, atoi(argv[4]),
                        atoi(argv[5]), size > 32 ? 32 : size, 4, 0, 1, 1);
    if (status)
        return 1;
    return fwrite(mask, 1, sizeof mask, stdout) != sizeof mask;
}
