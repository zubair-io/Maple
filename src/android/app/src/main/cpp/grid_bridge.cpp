// JNI for the Rust browse grid (#6599); the C entry points are in
// native/src/grid_abi.rs. Every call comes from the main thread.
#include <jni.h>
#include <android/native_window_jni.h>
#include <cstdint>

extern "C" {
const char *maple_android_error();
void *maple_android_grid_new(void *, void *, float, float);
void maple_android_grid_free(void *);
void maple_android_grid_detach(void *);
int maple_android_grid_attach(void *, void *);
uint32_t maple_android_grid_cell(void *);
int maple_android_grid_resize(void *, float, float, float);
int maple_android_grid_set_items(void *, uint32_t, uint32_t);
int maple_android_grid_set_spacing(void *, uint32_t, float, float, float);
int maple_android_grid_set_bottom_inset(void *, float);
float maple_android_grid_content_height(void *);
float maple_android_grid_set_scroll(void *, float);
void maple_android_grid_set_pull(void *, float);
int32_t maple_android_grid_next_request(void *);
bool maple_android_grid_deliver(void *, uint32_t, const uint8_t *, size_t, bool);
void maple_android_grid_fail(void *, uint32_t);
void maple_android_grid_reload(void *, uint32_t);
int32_t maple_android_grid_click(void *, float, float);
int maple_android_grid_render(void *);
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

extern "C" JNIEXPORT jlong JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridOpen(JNIEnv *env, jobject, jlong renderer, jobject surface, jfloat screenWidth, jfloat screenHeight) {
    ANativeWindow *window = ANativeWindow_fromSurface(env, surface);
    if (!window) { fail(env, "Android surface is unavailable"); return 0; }
    void *core = maple_android_grid_new(reinterpret_cast<void *>(renderer), window, screenWidth, screenHeight);
    if (!core) { ANativeWindow_release(window); fail(env, maple_android_error()); return 0; }
    return reinterpret_cast<jlong>(new Grid{core, window});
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
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridCell(JNIEnv *, jobject, jlong handle) { return static_cast<jint>(maple_android_grid_cell(grid(handle)->core)); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridResize(JNIEnv *env, jobject, jlong handle, jfloat width, jfloat height, jfloat density) {
    if (maple_android_grid_resize(grid(handle)->core, width, height, density) != 0) fail(env, maple_android_error());
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetItems(JNIEnv *, jobject, jlong handle, jint folders, jint photos) { maple_android_grid_set_items(grid(handle)->core, static_cast<uint32_t>(folders), static_cast<uint32_t>(photos)); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetSpacing(JNIEnv *, jobject, jlong handle, jint columns, jfloat gap, jfloat padding, jfloat radius) { maple_android_grid_set_spacing(grid(handle)->core, static_cast<uint32_t>(columns), gap, padding, radius); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetBottomInset(JNIEnv *, jobject, jlong handle, jfloat inset) { maple_android_grid_set_bottom_inset(grid(handle)->core, inset); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridReload(JNIEnv *, jobject, jlong handle, jint id) { maple_android_grid_reload(grid(handle)->core, static_cast<uint32_t>(id)); }
extern "C" JNIEXPORT jfloat JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridContentHeight(JNIEnv *, jobject, jlong handle) { return maple_android_grid_content_height(grid(handle)->core); }
extern "C" JNIEXPORT jfloat JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetScroll(JNIEnv *, jobject, jlong handle, jfloat scroll) { return maple_android_grid_set_scroll(grid(handle)->core, scroll); }
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridSetPull(JNIEnv *, jobject, jlong handle, jfloat pull) { maple_android_grid_set_pull(grid(handle)->core, pull); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridNextRequest(JNIEnv *, jobject, jlong handle) { return maple_android_grid_next_request(grid(handle)->core); }
extern "C" JNIEXPORT jboolean JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridDeliver(JNIEnv *env, jobject, jlong handle, jint id, jobject pixels, jboolean final) {
    const auto *bytes = static_cast<const uint8_t *>(env->GetDirectBufferAddress(pixels));
    const jlong length = env->GetDirectBufferCapacity(pixels);
    if (!bytes || length < 0) { fail(env, "Grid tile pixels must be a direct buffer"); return JNI_FALSE; }
    return maple_android_grid_deliver(grid(handle)->core, static_cast<uint32_t>(id), bytes, static_cast<size_t>(length), final == JNI_TRUE) ? JNI_TRUE : JNI_FALSE;
}
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridFail(JNIEnv *, jobject, jlong handle, jint id) { maple_android_grid_fail(grid(handle)->core, static_cast<uint32_t>(id)); }
extern "C" JNIEXPORT jint JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridClick(JNIEnv *, jobject, jlong handle, jfloat x, jfloat y) { return maple_android_grid_click(grid(handle)->core, x, y); }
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
extern "C" JNIEXPORT void JNICALL Java_app_justmaple_aperture_data_NativeBridge_gridRender(JNIEnv *env, jobject, jlong handle) {
    if (maple_android_grid_render(grid(handle)->core) < 0) fail(env, maple_android_error());
}
