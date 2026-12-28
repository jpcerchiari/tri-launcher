package tri.live;

import java.util.*;
import net.fabricmc.loader.impl.launch.FabricLauncherBase;
import org.objectweb.asm.*;
import org.objectweb.asm.tree.*;
import org.spongepowered.asm.mixin.extensibility.*;

/**
 * Um campo acrescentado a uma classe já iniciada nasce vazio: o `static {}` e o construtor já
 * passaram. Aqui, os valores iniciais dos mixins novos viram métodos chamados depois da troca.
 */
final class Initial {
	static byte[] move(String name, byte[] bytes, List<IMixinConfig> configs, Map<Class<?>, List<String>> statics, Map<Class<?>, List<String>> fields, Class<?> c) throws Exception {
		List<ClassNode> mixins = new ArrayList<>();
		for (IMixinConfig config : configs) {
			if (!config.getTargets().contains(name) && !config.getTargets().contains(name.replace('.', '/'))) continue;
			for (Object info : (Iterable<?>) Live.method(config.getClass(), "getMixinsFor", 1).invoke(config, name)) {
				byte[] raw = FabricLauncherBase.getLauncher().getClassByteArray(((IMixinInfo) info).getClassName(), false);
				ClassNode n = new ClassNode();
				new ClassReader(raw).accept(n, ClassReader.SKIP_DEBUG);
				mixins.add(n);
			}
		}
		if (mixins.isEmpty()) return bytes;
		ClassNode target = new ClassNode();
		new ClassReader(bytes).accept(target, 0);
		if ((target.access & Opcodes.ACC_INTERFACE) != 0) return bytes;
		boolean changed = false;
		int id = 0;
		for (ClassNode mixin : mixins) for (MethodNode m : mixin.methods) {
			boolean st = m.name.equals("<clinit>"), ctor = m.name.equals("<init>");
			if (!st && !ctor) continue;
			AbstractInsnNode start = m.instructions.getFirst();
			if (ctor) {
				while (start != null && !(start instanceof MethodInsnNode i && i.name.equals("<init>") && i.owner.equals(mixin.superName))) start = start.getNext();
				if (start == null) continue;
				while (start != null) { AbstractInsnNode p = start.getPrevious(); if (p == null) break; m.instructions.remove(p); }
				m.instructions.remove(start);
			}
			Set<String> written = new HashSet<>();
			for (AbstractInsnNode i : m.instructions) if (i instanceof FieldInsnNode f && (f.getOpcode() == Opcodes.PUTSTATIC || f.getOpcode() == Opcodes.PUTFIELD) && f.owner.equals(mixin.name)) written.add(f.name);
			if (written.isEmpty()) continue;
			String self = mixin.name;
			int n0 = id;
			var remapper = new org.objectweb.asm.commons.SimpleRemapper(Opcodes.ASM9, self, target.name) {
				@Override public String map(String key) { return key.equals(self) ? target.name : null; }
				// As lambdas ganham outro nome ao entrar no alvo; estas são cópias próprias.
				@Override public String mapMethodName(String owner, String n, String d) { return owner.equals(self) && n.startsWith("lambda$") ? "tri$" + n0 + "$" + n : n; }
			};
			// Só com campos que existem no alvo: um @Unique repetido ganha outro nome.
			boolean ok = true;
			for (String w : written) { boolean has = false; for (FieldNode f : target.fields) if (f.name.equals(w)) { f.access &= ~Opcodes.ACC_FINAL; has = true; } ok &= has; }
			if (!ok) { Live.log("sem valor inicial: " + mixin.name); continue; }
			String prefix = "tri$" + id + "$";
			Set<String> lambdas = new HashSet<>();
			for (MethodNode l : mixin.methods) if (l.name.startsWith("lambda$")) lambdas.add(l.name);
			String label = "tri$" + (st ? "static" : "init") + "$" + id++ + "$" + mixin.name.replace('/', '_');
			MethodNode copy = new MethodNode(Opcodes.ACC_PUBLIC | Opcodes.ACC_SYNTHETIC | (st ? Opcodes.ACC_STATIC : 0), label, "()V", null, null);
			m.accept(new org.objectweb.asm.commons.MethodRemapper(copy, remapper));
			target.methods.add(copy);
			for (MethodNode l : mixin.methods) if (lambdas.contains(l.name)) {
				MethodNode lc = new MethodNode(l.access, prefix + l.name, l.desc, null, null);
				l.accept(new org.objectweb.asm.commons.MethodRemapper(lc, remapper));
				target.methods.add(lc);
			}
			(st ? statics : fields).computeIfAbsent(c, k -> new ArrayList<>()).add(label);
			changed = true;
		}
		if (!changed) return bytes;
		ClassWriter w = new ClassWriter(ClassWriter.COMPUTE_MAXS);
		target.accept(w);
		return w.toByteArray();
	}

	static void instances(Map<Class<?>, List<String>> fields) {
		int count = 0;
		for (var e : fields.entrySet()) {
			Object[] all = Heap.of(e.getKey());
			for (Object o : all) for (String m : e.getValue()) Live.run(e.getKey(), m, o);
			count += all.length;
		}
		Live.log("valores iniciais em " + count + " objetos de " + fields.size() + " classes");
	}
}
