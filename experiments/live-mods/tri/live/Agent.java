package tri.live;

import java.lang.instrument.*;
import java.security.ProtectionDomain;
import org.objectweb.asm.*;
import org.objectweb.asm.tree.*;

/** Entrega a Instrumentation ao mod e afrouxa duas travas de "cedo/tarde demais". */
public final class Agent {
	public static void premain(String args, Instrumentation inst) {
		System.getProperties().put("tri.live.inst", inst);
		inst.addTransformer(new ClassFileTransformer() {
			@Override
			public byte[] transform(ClassLoader l, String name, Class<?> c, ProtectionDomain d, byte[] bytes) {
				if (name == null) return null;
				try {
					if (name.equals("net/fabricmc/loader/impl/launch/knot/MixinServiceKnot")) return edit(bytes, Agent::classTracker);
					if (name.equals("net/fabricmc/fabric/impl/client/keybinding/KeyBindingRegistryImpl")) return edit(bytes, Agent::keyBindings);
				} catch (Throwable t) { t.printStackTrace(); }
				return null;
			}
		});
	}

	static byte[] edit(byte[] bytes, java.util.function.Consumer<ClassNode> edit) {
		ClassNode node = new ClassNode();
		new ClassReader(bytes).accept(node, 0);
		edit.accept(node);
		ClassWriter w = new ClassWriter(ClassWriter.COMPUTE_MAXS);
		node.accept(w);
		return w.toByteArray();
	}

	/** Com a troca de classes ligada, um alvo já carregado não é problema. */
	static void classTracker(ClassNode node) {
		for (MethodNode m : node.methods) if (m.name.equals("isClassLoaded")) {
			InsnList in = new InsnList();
			LabelNode go = new LabelNode();
			in.add(new LdcInsnNode("tri.live.active"));
			in.add(new MethodInsnNode(Opcodes.INVOKESTATIC, "java/lang/Boolean", "getBoolean", "(Ljava/lang/String;)Z"));
			in.add(new JumpInsnNode(Opcodes.IFEQ, go));
			in.add(new InsnNode(Opcodes.ICONST_0));
			in.add(new InsnNode(Opcodes.IRETURN));
			in.add(go);
			in.add(new FrameNode(Opcodes.F_SAME, 0, null, 0, null));
			m.instructions.insert(in);
		}
	}

	/** As teclas novas entram na lista depois, em Game.keys(). */
	static void keyBindings(ClassNode node) {
		for (MethodNode m : node.methods) if (m.name.equals("registerKeyBinding"))
			for (AbstractInsnNode i : m.instructions.toArray())
				if (i instanceof FieldInsnNode f && f.name.equals("field_1690")) {
					m.instructions.insert(i, new InsnNode(Opcodes.ACONST_NULL));
					m.instructions.set(i, new InsnNode(Opcodes.POP));
				}
	}
}
