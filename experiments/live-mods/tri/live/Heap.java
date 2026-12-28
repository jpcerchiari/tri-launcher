package tri.live;

/** Acha os objetos vivos de uma classe, com a JVMTI. */
final class Heap {
	static { System.load(System.getProperty("tri.live.native")); }
	static native Object[] of(Class<?> c);
}
