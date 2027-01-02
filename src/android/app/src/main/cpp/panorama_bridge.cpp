// JNI for merging panoramas; the C entry points are in native/src/panorama_abi.rs.
#include <jni.h>
#include <cstdint>
#include <memory>
#include "jni_support.h"

extern "C" {
void *maple_android_panorama_new(const char *);
void maple_android_panorama_free(void *);
uint64_t maple_android_panorama_progress(const void *);
DetailPatch *maple_android_panorama_preview(const void *, bool, bool, uint32_t, uint64_t, const void *, uint32_t *);
int maple_android_panorama_merge(const void *, bool, bool, uint32_t, uint64_t, const void *, const char *);
}

extern "C" JNIEXPORT jlong JNICALL Java_app_justmaple_aperture_data_PanoramaBridge_create(JNIEnv *env, jobject, jstring paths) {
    Utf8 list(env, paths);
    if (env->ExceptionCheck()) return 0;
    void *panorama = maple_android_panorama_new(list.get());
    if (!panorama) check(env, -1);
    return reinterpret_cast<jlong>(panorama);
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_PanoramaBridge_close(JNIEnv *, jobject, jlong handle) {
    maple_android_panorama_free(reinterpret_cast<void *>(handle));
}
extern "C" JNIEXPORT jlong JNICALL Java_app_justmaple_aperture_data_PanoramaBridge_progress(JNIEnv *, jobject, jlong handle) {
    return static_cast<jlong>(maple_android_panorama_progress(reinterpret_cast<void *>(handle)));
}
extern "C" JNIEXPORT jobject JNICALL Java_app_justmaple_aperture_data_PanoramaBridge_preview(JNIEnv *env, jobject, jlong handle, jboolean dropWeak, jboolean align, jint strategy, jlong memory, jlong flag, jintArray full) {
    uint32_t size[2] = {0, 0};
    std::unique_ptr<DetailPatch, decltype(&maple_android_detail_patch_free)> patch(
        maple_android_panorama_preview(reinterpret_cast<void *>(handle), dropWeak, align, strategy, memory, reinterpret_cast<void *>(flag), size),
        maple_android_detail_patch_free);
    if (!patch) { check(env, -1); return nullptr; }
    const jint sides[2] = {static_cast<jint>(size[0]), static_cast<jint>(size[1])};
    env->SetIntArrayRegion(full, 0, 2, sides);
    if (env->ExceptionCheck()) return nullptr;
    return patchBitmap(env, patch.get());
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_PanoramaBridge_merge(JNIEnv *env, jobject, jlong handle, jboolean dropWeak, jboolean align, jint strategy, jlong memory, jlong flag, jstring destination) {
    Utf8 path(env, destination);
    if (env->ExceptionCheck()) return;
    check(env, maple_android_panorama_merge(reinterpret_cast<void *>(handle), dropWeak, align, strategy, memory, reinterpret_cast<void *>(flag), path.get()));
}
