#include <jni.h>
#include "_cgo_export.h"

static JavaVM *vm;
static jclass core;
static jmethodID protect;

JNIEXPORT jint JNICALL JNI_OnLoad(JavaVM *java, void *reserved) {
    JNIEnv *env;
    if ((*java)->GetEnv(java, (void **)&env, JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
    jclass local = (*env)->FindClass(env, "org/mseek/app/Core");
    if (!local) return JNI_ERR;
    core = (*env)->NewGlobalRef(env, local);
    if (!core) return JNI_ERR;
    protect = (*env)->GetStaticMethodID(env, core, "protectSocket", "(I)Z");
    vm = java;
    return protect ? JNI_VERSION_1_6 : JNI_ERR;
}

int protect_socket(int fd) {
    JNIEnv *env;
    jint state = (*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6);
    if (state == JNI_EDETACHED) {
        if ((*vm)->AttachCurrentThread(vm, &env, NULL) != JNI_OK) return 0;
    } else if (state != JNI_OK) return 0;
    jboolean result = (*env)->CallStaticBooleanMethod(env, core, protect, fd);
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionClear(env);
        result = JNI_FALSE;
    }
    if (state == JNI_EDETACHED) (*vm)->DetachCurrentThread(vm);
    return result;
}

static jstring take_string(JNIEnv *env, char *text) {
    if (!text) return NULL;
    jstring result = (*env)->NewStringUTF(env, text);
    mseek_free(text);
    return result;
}

JNIEXPORT jstring JNICALL Java_org_mseek_app_Core_network(JNIEnv *env, jobject self) {
    return take_string(env, mseek_tunnel_network());
}

JNIEXPORT jstring JNICALL Java_org_mseek_app_Core_attach(JNIEnv *env, jobject self, jint fd, jstring home, jboolean all) {
    const char *path = (*env)->GetStringUTFChars(env, home, NULL);
    if (!path) return NULL;
    char *error = mseek_attach_tun(fd, (char *)path, all);
    (*env)->ReleaseStringUTFChars(env, home, path);
    return take_string(env, error);
}

JNIEXPORT jbyteArray JNICALL Java_org_mseek_app_Core_request(JNIEnv *env, jobject self, jbyteArray data) {
    jsize size = (*env)->GetArrayLength(env, data);
    jbyte *bytes = (*env)->GetByteArrayElements(env, data, NULL);
    if (!bytes) return NULL;
    size_t length;
    void *response = mseek_handle_message(bytes, size, &length);
    (*env)->ReleaseByteArrayElements(env, data, bytes, JNI_ABORT);
    jbyteArray result = (*env)->NewByteArray(env, length);
    if (result) (*env)->SetByteArrayRegion(env, result, 0, length, response);
    mseek_free(response);
    return result;
}

JNIEXPORT void JNICALL Java_org_mseek_app_Core_detach(JNIEnv *env, jobject self) {
    mseek_detach_tun();
}
