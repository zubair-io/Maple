// JNI for the Rust browse grid; the C entry points are in
// native/src/grid_abi.rs, grid_labels.rs, grid_photos.rs and grid_zoom.rs. Every call comes from the main thread.
#include <jni.h>
#include <android/native_window_jni.h>
#include <cstdint>

extern "C" {
const char *maple_android_error();
void *maple_android_grid_new(void *, float, float);
void maple_android_grid_free(void *);
void maple_android_grid_detach(void *);
int maple_android_grid_attach(void *, void *);
int maple_android_grid_resize(void *, float, float, float);
bool maple_android_grid_arrange(void *, const float *, size_t, float, const int32_t *);
void maple_android_grid_set_head(void *, float);
float maple_android_grid_visual_scroll(void *);
int32_t maple_android_grid_hit(void *, float, float);
bool maple_android_grid_rect(void *, uint32_t, float *);
uint64_t maple_android_grid_shown(void *);
uint32_t maple_android_grid_missing(void *);
bool maple_android_grid_is_placed(void *);
void maple_android_grid_set_looks(void *, const uint32_t *, const uint32_t *, size_t);
void maple_android_grid_set_frame_inset(void *, float);
bool maple_android_grid_set_mark(void *, uint32_t, uint32_t, uint32_t, const uint8_t *, size_t);
bool maple_android_grid_set_labels(void *, const int64_t *, const float *, size_t);
int32_t maple_android_grid_next_label(void *, bool);
bool maple_android_grid_set_label(void *, uint32_t, uint32_t, uint32_t, const uint8_t *, size_t);
int maple_android_grid_set_spacing(void *, uint32_t, float, float, float);
int maple_android_grid_set_bottom_inset(void *, float);
float maple_android_grid_content_height(void *);
float maple_android_grid_set_scroll(void *, float);
void maple_android_grid_set_pull(void *, float);
int32_t maple_android_grid_next_request(void *);
int32_t maple_android_grid_next_dropped(void *);
bool maple_android_grid_deliver(void *, uint32_t, uint32_t, uint32_t, const uint8_t *, size_t, bool);
void maple_android_grid_fail(void *, uint32_t);
void maple_android_grid_reload(void *, uint32_t);
void maple_android_grid_recheck(void *);
int maple_android_grid_render(void *);
uint64_t maple_android_grid_size(void *);
int maple_android_grid_draw_into(void *, uint8_t *, size_t);
bool maple_android_grid_pinch_begin(void *, float, float);
void maple_android_grid_pinch_move(void *, float, float, float, double);
void maple_android_grid_pinch_end(void *, double);
bool maple_android_grid_advance(void *, float);
float maple_android_grid_scroll(void *);
void maple_android_grid_set_calm(void *, bool);
float maple_android_grid_zoom(void *);
void maple_android_grid_set_zoom(void *, float);
void maple_android_grid_set_aspect(void *, uint32_t, float);
uint32_t maple_android_grid_whole_side(void *);
int32_t maple_android_grid_next_whole_request(void *);
int32_t maple_android_grid_next_whole_dropped(void *);
void maple_android_grid_wait_whole(void *, uint32_t);
void maple_android_grid_fail_whole(void *, uint32_t);
bool maple_android_grid_deliver_whole(void *, uint32_t, uint32_t, uint32_t, const uint8_t *, size_t, bool);
}

namespace {
struct Grid {
    void *core;
    ANativeWindow *window;
    ~Grid() {
        maple_android_grid_free(core);
        if (window) ANativeWindow_release(window);
    }
};
Grid *grid(jlong handle) { return reinterpret_cast<Grid *>(handle); }
void fail(JNIEnv *env, const char *message) {
    if (!env->ExceptionCheck()) env->ThrowNew(env->FindClass("java/lang/IllegalStateException"), message);
}
}

extern "C" JNIEXPORT jlong JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridOpen(JNIEnv *env, jobject, jlong renderer, jfloat screenWidth, jfloat screenHeight) {
    void *core = maple_android_grid_new(reinterpret_cast<void *>(renderer), screenWidth, screenHeight);
    if (!core) { fail(env, maple_android_error()); return 0; }
    return reinterpret_cast<jlong>(new Grid{core, nullptr});
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridClose(JNIEnv *, jobject, jlong handle) { delete grid(handle); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridDetach(JNIEnv *, jobject, jlong handle) {
    Grid *target = grid(handle);
    maple_android_grid_detach(target->core);
    if (target->window) ANativeWindow_release(target->window);
    target->window = nullptr;
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridAttach(JNIEnv *env, jobject, jlong handle, jobject surface) {
    Grid *target = grid(handle);
    ANativeWindow *window = ANativeWindow_fromSurface(env, surface);
    if (!window) { fail(env, "Android surface is unavailable"); return; }
    if (maple_android_grid_attach(target->core, window) != 0) { ANativeWindow_release(window); fail(env, maple_android_error()); return; }
    if (target->window) ANativeWindow_release(target->window);
    target->window = window;
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridResize(JNIEnv *env, jobject, jlong handle, jfloat width, jfloat height, jfloat density) {
    if (maple_android_grid_resize(grid(handle)->core, width, height, density) != 0) fail(env, maple_android_error());
}
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridArrange(JNIEnv *env, jobject, jlong handle, jfloatArray rects, jfloat height, jintArray previous) {
    const jsize photos = env->GetArrayLength(rects) / 4;
    if (previous && env->GetArrayLength(previous) != photos) { fail(env, "Every photo needs its previous index"); return JNI_FALSE; }
    jfloat *places = env->GetFloatArrayElements(rects, nullptr);
    jint *before = previous ? env->GetIntArrayElements(previous, nullptr) : nullptr;
    const bool drawn = places && (before || !previous) &&
        maple_android_grid_arrange(grid(handle)->core, places, static_cast<size_t>(photos), height, before);
    if (before) env->ReleaseIntArrayElements(previous, before, JNI_ABORT);
    if (places) env->ReleaseFloatArrayElements(rects, places, JNI_ABORT);
    return drawn ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetHead(JNIEnv *, jobject, jlong handle, jfloat head) { maple_android_grid_set_head(grid(handle)->core, head); }
extern "C" JNIEXPORT jfloat JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridVisualScroll(JNIEnv *, jobject, jlong handle) { return maple_android_grid_visual_scroll(grid(handle)->core); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridHit(JNIEnv *, jobject, jlong handle, jfloat x, jfloat y) { return maple_android_grid_hit(grid(handle)->core, x, y); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridRect(JNIEnv *env, jobject, jlong handle, jint id, jfloatArray rect) {
    float values[4];
    if (!maple_android_grid_rect(grid(handle)->core, static_cast<uint32_t>(id), values)) return JNI_FALSE;
    env->SetFloatArrayRegion(rect, 0, 4, values);
    return JNI_TRUE;
}
extern "C" JNIEXPORT jlong JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridShown(JNIEnv *, jobject, jlong handle) { return static_cast<jlong>(maple_android_grid_shown(grid(handle)->core)); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridMissing(JNIEnv *, jobject, jlong handle) { return static_cast<jint>(maple_android_grid_missing(grid(handle)->core)); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridIsPlaced(JNIEnv *, jobject, jlong handle) { return maple_android_grid_is_placed(grid(handle)->core) ? JNI_TRUE : JNI_FALSE; }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetLooks(JNIEnv *env, jobject, jlong handle, jintArray ids, jintArray looks) {
    const jsize count = env->GetArrayLength(ids);
    if (env->GetArrayLength(looks) != count) { fail(env, "Every photo needs a look"); return; }
    jint *photos = env->GetIntArrayElements(ids, nullptr);
    jint *bits = env->GetIntArrayElements(looks, nullptr);
    if (photos && bits)
        maple_android_grid_set_looks(grid(handle)->core, reinterpret_cast<const uint32_t *>(photos), reinterpret_cast<const uint32_t *>(bits), static_cast<size_t>(count));
    if (bits) env->ReleaseIntArrayElements(looks, bits, JNI_ABORT);
    if (photos) env->ReleaseIntArrayElements(ids, photos, JNI_ABORT);
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetFrameInset(JNIEnv *, jobject, jlong handle, jfloat inset) { maple_android_grid_set_frame_inset(grid(handle)->core, inset); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetMark(JNIEnv *env, jobject, jlong handle, jint number, jint width, jint height, jobject pixels) {
    const auto *bytes = static_cast<const uint8_t *>(env->GetDirectBufferAddress(pixels));
    const jlong length = env->GetDirectBufferCapacity(pixels);
    if (!bytes || length < 0) { fail(env, "Mark pixels must be a direct buffer"); return JNI_FALSE; }
    return maple_android_grid_set_mark(grid(handle)->core, static_cast<uint32_t>(number), static_cast<uint32_t>(width), static_cast<uint32_t>(height), bytes, static_cast<size_t>(length)) ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetLabels(JNIEnv *env, jobject, jlong handle, jlongArray keys, jfloatArray rects) {
    const jsize count = env->GetArrayLength(keys);
    if (env->GetArrayLength(rects) != count * 4) { fail(env, "Every label needs a place"); return JNI_FALSE; }
    jlong *numbers = env->GetLongArrayElements(keys, nullptr);
    jfloat *places = env->GetFloatArrayElements(rects, nullptr);
    const bool drawn = numbers && places &&
        maple_android_grid_set_labels(grid(handle)->core, reinterpret_cast<const int64_t *>(numbers), places, static_cast<size_t>(count));
    if (places) env->ReleaseFloatArrayElements(rects, places, JNI_ABORT);
    if (numbers) env->ReleaseLongArrayElements(keys, numbers, JNI_ABORT);
    return drawn ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridNextLabel(JNIEnv *, jobject, jlong handle, jboolean onScreen) { return maple_android_grid_next_label(grid(handle)->core, onScreen == JNI_TRUE); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetLabel(JNIEnv *env, jobject, jlong handle, jint id, jint width, jint height, jobject pixels) {
    const auto *bytes = static_cast<const uint8_t *>(env->GetDirectBufferAddress(pixels));
    const jlong length = env->GetDirectBufferCapacity(pixels);
    if (!bytes || length < 0) { fail(env, "Label pixels must be a direct buffer"); return JNI_FALSE; }
    return maple_android_grid_set_label(grid(handle)->core, static_cast<uint32_t>(id), static_cast<uint32_t>(width), static_cast<uint32_t>(height), bytes, static_cast<size_t>(length)) ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetSpacing(JNIEnv *, jobject, jlong handle, jint columns, jfloat gap, jfloat padding, jfloat radius) { maple_android_grid_set_spacing(grid(handle)->core, static_cast<uint32_t>(columns), gap, padding, radius); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetBottomInset(JNIEnv *, jobject, jlong handle, jfloat inset) { maple_android_grid_set_bottom_inset(grid(handle)->core, inset); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridReload(JNIEnv *, jobject, jlong handle, jint id) { maple_android_grid_reload(grid(handle)->core, static_cast<uint32_t>(id)); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridRecheck(JNIEnv *, jobject, jlong handle) { maple_android_grid_recheck(grid(handle)->core); }
extern "C" JNIEXPORT jfloat JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridContentHeight(JNIEnv *, jobject, jlong handle) { return maple_android_grid_content_height(grid(handle)->core); }
extern "C" JNIEXPORT jfloat JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetScroll(JNIEnv *, jobject, jlong handle, jfloat scroll) { return maple_android_grid_set_scroll(grid(handle)->core, scroll); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetPull(JNIEnv *, jobject, jlong handle, jfloat pull) { maple_android_grid_set_pull(grid(handle)->core, pull); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridNextRequest(JNIEnv *, jobject, jlong handle) { return maple_android_grid_next_request(grid(handle)->core); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridNextDropped(JNIEnv *, jobject, jlong handle) { return maple_android_grid_next_dropped(grid(handle)->core); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridDeliver(JNIEnv *env, jobject, jlong handle, jint id, jint width, jint height, jobject pixels, jboolean sharp) {
    const auto *bytes = static_cast<const uint8_t *>(env->GetDirectBufferAddress(pixels));
    const jlong length = env->GetDirectBufferCapacity(pixels);
    if (!bytes || length < 0) { fail(env, "Grid tile pixels must be a direct buffer"); return JNI_FALSE; }
    return maple_android_grid_deliver(grid(handle)->core, static_cast<uint32_t>(id), static_cast<uint32_t>(width), static_cast<uint32_t>(height), bytes, static_cast<size_t>(length), sharp == JNI_TRUE) ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridFail(JNIEnv *, jobject, jlong handle, jint id) { maple_android_grid_fail(grid(handle)->core, static_cast<uint32_t>(id)); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridPinchBegin(JNIEnv *, jobject, jlong handle, jfloat x, jfloat y) { return maple_android_grid_pinch_begin(grid(handle)->core, x, y) ? JNI_TRUE : JNI_FALSE; }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridPinchMove(JNIEnv *, jobject, jlong handle, jfloat x, jfloat y, jfloat scale, jdouble time) { maple_android_grid_pinch_move(grid(handle)->core, x, y, scale, time); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridPinchEnd(JNIEnv *, jobject, jlong handle, jdouble time) { maple_android_grid_pinch_end(grid(handle)->core, time); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridAdvance(JNIEnv *, jobject, jlong handle, jfloat seconds) { return maple_android_grid_advance(grid(handle)->core, seconds) ? JNI_TRUE : JNI_FALSE; }
extern "C" JNIEXPORT jfloat JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridScroll(JNIEnv *, jobject, jlong handle) { return maple_android_grid_scroll(grid(handle)->core); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetCalm(JNIEnv *, jobject, jlong handle, jboolean calm) { maple_android_grid_set_calm(grid(handle)->core, calm == JNI_TRUE); }
extern "C" JNIEXPORT jfloat JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridZoom(JNIEnv *, jobject, jlong handle) { return maple_android_grid_zoom(grid(handle)->core); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetZoom(JNIEnv *, jobject, jlong handle, jfloat zoom) { maple_android_grid_set_zoom(grid(handle)->core, zoom); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetAspect(JNIEnv *, jobject, jlong handle, jint id, jfloat aspect) { maple_android_grid_set_aspect(grid(handle)->core, static_cast<uint32_t>(id), aspect); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridWholeSide(JNIEnv *, jobject, jlong handle) { return static_cast<jint>(maple_android_grid_whole_side(grid(handle)->core)); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridNextWholeRequest(JNIEnv *, jobject, jlong handle) { return maple_android_grid_next_whole_request(grid(handle)->core); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridNextWholeDropped(JNIEnv *, jobject, jlong handle) { return maple_android_grid_next_whole_dropped(grid(handle)->core); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridWaitWhole(JNIEnv *, jobject, jlong handle, jint id) { maple_android_grid_wait_whole(grid(handle)->core, static_cast<uint32_t>(id)); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridFailWhole(JNIEnv *, jobject, jlong handle, jint id) { maple_android_grid_fail_whole(grid(handle)->core, static_cast<uint32_t>(id)); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridDeliverWhole(JNIEnv *env, jobject, jlong handle, jint id, jint width, jint height, jobject pixels, jboolean sharp) {
    const auto *bytes = static_cast<const uint8_t *>(env->GetDirectBufferAddress(pixels));
    const jlong length = env->GetDirectBufferCapacity(pixels);
    if (!bytes || length < 0) { fail(env, "Whole photo pixels must be a direct buffer"); return JNI_FALSE; }
    return maple_android_grid_deliver_whole(grid(handle)->core, static_cast<uint32_t>(id), static_cast<uint32_t>(width), static_cast<uint32_t>(height), bytes, static_cast<size_t>(length), sharp == JNI_TRUE) ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridRender(JNIEnv *env, jobject, jlong handle) {
    const int drawn = maple_android_grid_render(grid(handle)->core);
    if (drawn < 0) fail(env, maple_android_error());
    return drawn > 0 ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT jlong JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSize(JNIEnv *, jobject, jlong handle) { return static_cast<jlong>(maple_android_grid_size(grid(handle)->core)); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridDrawInto(JNIEnv *env, jobject, jlong handle, jobject pixels) {
    auto *bytes = static_cast<uint8_t *>(env->GetDirectBufferAddress(pixels));
    const jlong length = env->GetDirectBufferCapacity(pixels);
    if (!bytes || length < 0) { fail(env, "Picture pixels must be a direct buffer"); return; }
    if (maple_android_grid_draw_into(grid(handle)->core, bytes, static_cast<size_t>(length)) != 0) fail(env, maple_android_error());
}
