#include <jvmti.h>
static jvmtiIterationControl JNICALL mark(jlong ct, jlong size, jlong *tag, void *u) { *tag = 77; return JVMTI_ITERATION_CONTINUE; }
JNIEXPORT jobjectArray JNICALL Java_tri_live_Heap_of(JNIEnv *env, jclass self, jclass c) {
  static jvmtiEnv *ti; JavaVM *vm;
  if (!ti) { jvmtiCapabilities k = {0}; (*env)->GetJavaVM(env, &vm); (*vm)->GetEnv(vm, (void **)&ti, JVMTI_VERSION_1_2); k.can_tag_objects = 1; (*ti)->AddCapabilities(ti, &k); }
  (*ti)->IterateOverInstancesOfClass(ti, c, JVMTI_HEAP_OBJECT_EITHER, mark, 0);
  jlong tag = 77; jint n = 0; jobject *found;
  (*ti)->GetObjectsWithTags(ti, 1, &tag, &n, &found, 0);
  jobjectArray out = (*env)->NewObjectArray(env, n, (*env)->FindClass(env, "java/lang/Object"), 0);
  for (jint i = 0; i < n; i++) { (*env)->SetObjectArrayElement(env, out, i, found[i]); (*ti)->SetTag(ti, found[i], 0); (*env)->DeleteLocalRef(env, found[i]); }
  (*ti)->Deallocate(ti, (unsigned char *)found);
  return out;
}
