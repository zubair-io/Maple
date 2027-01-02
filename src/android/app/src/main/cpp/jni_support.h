// What every JNI bridge file shares: strings in, pictures out, and native errors as exceptions.
#pragma once
#include <jni.h>
#include <android/bitmap.h>
#include <cstdint>
#include <string>

extern "C" {
const char *maple_android_error();
struct DetailPatch { uint32_t width, height, target, channels; const uint8_t *pixels; };
void maple_android_detail_patch_free(DetailPatch *);
}

class Utf8 {
    std::string value;
    bool valid = false;
public:
    // JNI's GetStringUTFChars uses modified UTF-8, which Rust correctly rejects
    // for supplementary characters. Convert Java UTF-16 to standard UTF-8.
    Utf8(JNIEnv *env, jstring input) {
        if (!input || env->ExceptionCheck()) return;
        const jchar *chars = env->GetStringChars(input, nullptr);
        if (!chars) return;
        const jsize length = env->GetStringLength(input);
        for (jsize i = 0; i < length; ++i) {
            uint32_t point = chars[i];
            if (point >= 0xd800 && point <= 0xdbff && i + 1 < length && chars[i + 1] >= 0xdc00 && chars[i + 1] <= 0xdfff) {
                point = 0x10000 + ((point - 0xd800) << 10) + (chars[++i] - 0xdc00);
            } else if (point >= 0xd800 && point <= 0xdfff) point = 0xfffd;
            if (point < 0x80) value.push_back(static_cast<char>(point));
            else if (point < 0x800) {
                value.push_back(static_cast<char>(0xc0 | (point >> 6)));
                value.push_back(static_cast<char>(0x80 | (point & 0x3f)));
            } else if (point < 0x10000) {
                value.push_back(static_cast<char>(0xe0 | (point >> 12)));
                value.push_back(static_cast<char>(0x80 | ((point >> 6) & 0x3f)));
                value.push_back(static_cast<char>(0x80 | (point & 0x3f)));
            } else {
                value.push_back(static_cast<char>(0xf0 | (point >> 18)));
                value.push_back(static_cast<char>(0x80 | ((point >> 12) & 0x3f)));
                value.push_back(static_cast<char>(0x80 | ((point >> 6) & 0x3f)));
                value.push_back(static_cast<char>(0x80 | (point & 0x3f)));
            }
        }
        env->ReleaseStringChars(input, chars);
        valid = true;
    }
    const char *get() const { return valid ? value.c_str() : nullptr; }
};
inline void check(JNIEnv *env, int result) {
    if (result != 0 && !env->ExceptionCheck()) env->ThrowNew(env->FindClass("java/lang/IllegalStateException"), maple_android_error());
}
inline jobject patchBitmap(JNIEnv *env, const DetailPatch *patch) {
    jclass configClass = env->FindClass("android/graphics/Bitmap$Config");
    jclass colorClass = env->FindClass("android/graphics/ColorSpace");
    jclass namedClass = env->FindClass("android/graphics/ColorSpace$Named");
    jclass bitmapClass = env->FindClass("android/graphics/Bitmap");
    if (env->ExceptionCheck()) return nullptr;
    jobject config = env->GetStaticObjectField(configClass, env->GetStaticFieldID(configClass, "ARGB_8888", "Landroid/graphics/Bitmap$Config;"));
    jobject named = env->GetStaticObjectField(namedClass, env->GetStaticFieldID(namedClass, patch->target == 1 ? "DISPLAY_P3" : "SRGB", "Landroid/graphics/ColorSpace$Named;"));
    jobject color = env->CallStaticObjectMethod(colorClass, env->GetStaticMethodID(colorClass, "get", "(Landroid/graphics/ColorSpace$Named;)Landroid/graphics/ColorSpace;"), named);
    if (env->ExceptionCheck()) return nullptr;
    jobject bitmap = env->CallStaticObjectMethod(bitmapClass,
        env->GetStaticMethodID(bitmapClass, "createBitmap", "(IILandroid/graphics/Bitmap$Config;ZLandroid/graphics/ColorSpace;)Landroid/graphics/Bitmap;"),
        static_cast<jint>(patch->width), static_cast<jint>(patch->height), config, patch->channels == 4, color);
    if (!bitmap || env->ExceptionCheck()) return nullptr;
    AndroidBitmapInfo info{};
    void *storage = nullptr;
    if (AndroidBitmap_getInfo(env, bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS || info.format != ANDROID_BITMAP_FORMAT_RGBA_8888 ||
        AndroidBitmap_lockPixels(env, bitmap, &storage) != ANDROID_BITMAP_RESULT_SUCCESS) {
        env->ThrowNew(env->FindClass("java/lang/IllegalStateException"), "Bitmap storage is unavailable");
        return nullptr;
    }
    // Write encoded samples directly. Bitmap.setPixels would reinterpret P3
    // samples as sRGB integers and convert them a second time.
    for (uint32_t row = 0; row < patch->height; ++row) {
        auto *out = static_cast<uint8_t *>(storage) + row * info.stride;
        const auto *in = patch->pixels + static_cast<size_t>(row) * patch->width * patch->channels;
        for (uint32_t column = 0; column < patch->width; ++column) {
            const auto *sample = in + column * patch->channels;
            const uint32_t alpha = patch->channels == 4 ? sample[3] : 255;
            // Bitmaps hold premultiplied samples.
            for (uint32_t c = 0; c < 3; ++c) out[column * 4 + c] = static_cast<uint8_t>((sample[c] * alpha + 127) / 255);
            out[column * 4 + 3] = static_cast<uint8_t>(alpha);
        }
    }
    AndroidBitmap_unlockPixels(env, bitmap);
    return bitmap;
}
