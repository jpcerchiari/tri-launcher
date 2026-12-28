package tri.live;

import java.io.*;
import java.lang.instrument.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;
import java.util.stream.*;
import net.fabricmc.api.*;
import net.fabricmc.loader.api.entrypoint.*;
import net.fabricmc.loader.api.metadata.ModDependency;
import net.fabricmc.loader.impl.*;
import net.fabricmc.loader.impl.discovery.*;
import net.fabricmc.loader.impl.launch.FabricLauncherBase;
import net.fabricmc.loader.impl.metadata.*;
import net.fabricmc.loader.impl.lib.classtweaker.api.*;
import org.objectweb.asm.*;
import org.objectweb.asm.tree.*;
import org.spongepowered.asm.mixin.*;
import org.spongepowered.asm.mixin.extensibility.*;
import org.spongepowered.asm.mixin.transformer.*;

/** Carrega mods Fabric em um jogo já aberto. */
public final class Live {
	static final Instrumentation INST = (Instrumentation) System.getProperties().get("tri.live.inst");
	static final FabricLoaderImpl LOADER = FabricLoaderImpl.INSTANCE;
	static final StringBuilder LOG = new StringBuilder();

	static void log(String s) { System.out.println("[tri-live] " + s); LOG.append(s).append('\n'); }

	static Field field(Class<?> c, String name) throws Exception {
		for (; c != null; c = c.getSuperclass())
			for (Field f : c.getDeclaredFields()) if (f.getName().equals(name)) { f.setAccessible(true); return f; }
		throw new NoSuchFieldException(name);
	}
	@SuppressWarnings("unchecked") static <T> T get(Object o, String name) throws Exception { return (T) field(o.getClass(), name).get(o); }
	static Method method(Class<?> c, String name, int params) throws Exception {
		for (; c != null; c = c.getSuperclass())
			for (Method m : c.getDeclaredMethods()) if (m.getName().equals(name) && m.getParameterCount() == params) { m.setAccessible(true); return m; }
		throw new NoSuchMethodException(name);
	}

	/** Mods de uma pasta que ainda não estão no jogo, com os embutidos. */
	static List<ModCandidateImpl> discover(Path dir) throws Exception {
		VersionOverrides vo = new VersionOverrides();
		ModDiscoverer d = new ModDiscoverer(vo, LOADER.getDependencyOverrides());
		d.addCandidateFinder(new DirectoryModCandidateFinder(dir, false));
		List<ModCandidateImpl> found = d.discoverMods(LOADER, new HashMap<>());
		Map<String, ModCandidateImpl> best = new LinkedHashMap<>();
		for (ModCandidateImpl c : found) {
			if (LOADER.isModLoaded(c.getId()) || c.isBuiltin()) continue;
			best.merge(c.getId(), c, (a, b) -> a.getVersion().compareTo(b.getVersion()) >= 0 ? a : b);
		}
		// Um mod vem depois dos que ele exige.
		List<ModCandidateImpl> sorted = new ArrayList<>();
		Set<String> seen = new HashSet<>();
		for (ModCandidateImpl c : best.values()) visit(c, best, seen, sorted);
		return sorted;
	}
	static void visit(ModCandidateImpl c, Map<String, ModCandidateImpl> all, Set<String> seen, List<ModCandidateImpl> out) {
		if (!seen.add(c.getId())) return;
		for (ModDependency dep : c.getMetadata().getDependencies()) {
			ModCandidateImpl o = all.get(dep.getModId());
			if (o != null && dep.getKind() == ModDependency.Kind.DEPENDS) visit(o, all, seen, out);
		}
		out.add(c);
	}

	static void check(List<ModCandidateImpl> mods) {
		Map<String, net.fabricmc.loader.api.Version> versions = new HashMap<>();
		for (var m : LOADER.getAllMods()) {
			versions.put(m.getMetadata().getId(), m.getMetadata().getVersion());
			for (String p : m.getMetadata().getProvides()) versions.put(p, m.getMetadata().getVersion());
		}
		for (var m : mods) { versions.put(m.getId(), m.getVersion()); for (String p : m.getProvides()) versions.put(p, m.getVersion()); }
		for (var m : mods) for (ModDependency d : m.getMetadata().getDependencies()) {
			var v = versions.get(d.getModId());
			if (d.getKind() == ModDependency.Kind.DEPENDS && (v == null || !d.matches(v)) || d.getKind() == ModDependency.Kind.BREAKS && v != null && d.matches(v))
				throw new IllegalStateException(m.getId() + " " + d + " (tem " + v + ")");
		}
	}

	static List<ModContainerImpl> added = new ArrayList<>();

	/** Tudo até os pontos de entrada: arquivos, acessos e mixins. */
	static void install(Path dir) throws Exception {
		List<ModCandidateImpl> mods = discover(dir);
		log("mods: " + mods.stream().map(m -> m.getId() + " " + m.getVersion()).collect(Collectors.joining(", ")));
		check(mods);
		for (ModCandidateImpl m : mods) for (String e : List.of("preLaunch", "mm:early_risers"))
			if (!m.getMetadata().getEntrypoints(e).isEmpty()) log("aviso: " + m.getId() + " usa " + e);
		Path out = LOADER.getGameDir().resolve(".fabric/processedMods");
		Files.createDirectories(out);
		List<ModContainerImpl> all = get(LOADER, "mods");
		int before = all.size();
		Method addMod = method(FabricLoaderImpl.class, "addMod", 1);
		for (ModCandidateImpl m : mods) {
			if (!m.hasPath()) method(ModCandidateImpl.class, "setPaths", 1).invoke(m, List.of((Path) method(ModCandidateImpl.class, "copyToDir", 2).invoke(m, out, false)));
			addMod.invoke(LOADER, m);
		}
		added = new ArrayList<>(all.subList(before, all.size()));
		Map<String, net.fabricmc.loader.api.LanguageAdapter> adapters = get(LOADER, "adapterMap");
		Object storage = get(LOADER, "entrypointStorage");
		Method add = method(storage.getClass(), "add", 4);
		for (ModContainerImpl m : added) for (Path p : m.getCodeSourcePaths()) FabricLauncherBase.getLauncher().addToClassPath(p);
		ClassLoader knot = FabricLauncherBase.getLauncher().getTargetClassLoader();
		for (ModContainerImpl m : added)
			for (var e : m.getInfo().getLanguageAdapterDefinitions().entrySet())
				adapters.put(e.getKey(), (net.fabricmc.loader.api.LanguageAdapter) Class.forName(e.getValue(), true, knot).getDeclaredConstructor().newInstance());
		for (ModContainerImpl m : added)
			for (String key : m.getInfo().getEntrypointKeys())
				for (EntrypointMetadata in : m.getInfo().getEntrypoints(key)) add.invoke(storage, m, key, in, adapters);
		transform();
	}

	static Object delegate, transformer, processor;

	static void transform() throws Exception {
		ClassLoader knot = FabricLauncherBase.getLauncher().getTargetClassLoader();
		delegate = method(knot.getClass(), "getDelegate", 0).invoke(knot);
		transformer = get(delegate, "mixinTransformer");
		processor = get(transformer, "processor");

		// 1. Acessos: guarda quais classes os mods novos abrem.
		Set<String> targets = new LinkedHashSet<>();
		ClassTweakerReader reader = ClassTweakerReader.create(LOADER.getClassTweaker());
		String ns = FabricLauncherBase.getLauncher().getMappingConfiguration().getRuntimeNamespace();
		for (ModContainerImpl m : added) {
			String at = m.getMetadata().getClassTweaker();
			if (at == null) continue;
			byte[] text = Files.readAllBytes(m.findPath(at).orElseThrow());
			reader.read(text, ns);
			ClassTweaker own = ClassTweaker.newInstance();
			ClassTweakerReader.create(own).read(text, ns);
			targets.addAll(own.getTargets());
		}
		int opened = targets.size();

		// 2. Mixins.
		Map<String, ModContainerImpl> owners = new LinkedHashMap<>();
		for (ModContainerImpl m : added) for (String c : m.getMetadata().getMixinConfigs(EnvType.CLIENT)) { owners.put(c, m); Mixins.addConfiguration(c); }
		for (var c : Mixins.getConfigs()) {
			ModContainerImpl m = owners.get(c.getName());
			if (m == null) continue;
			c.getConfig().decorate(FabricUtil.KEY_MOD_ID, m.getMetadata().getId());
			Class<?> deco = Class.forName("net.fabricmc.loader.impl.launch.FabricMixinBootstrap$MixinConfigDecorator");
			c.getConfig().decorate(FabricUtil.KEY_COMPATIBILITY, method(deco, "getMixinCompat", 1).invoke(null, m));
		}
		Method select = method(processor.getClass(), "select", 1);
		select.invoke(processor, MixinEnvironment.getCurrentEnvironment());
		List<IMixinConfig> configs = new ArrayList<>();
		for (Object c : (List<?>) get(processor, "configs")) if (owners.containsKey(((IMixinConfig) c).getName())) configs.add((IMixinConfig) c);
		Set<String> mixed = new LinkedHashSet<>();
		for (IMixinConfig c : configs) mixed.addAll(c.getTargets());
		targets.addAll(mixed);
		log("acessos em " + opened + " classes, mixins em " + mixed.size());

		// 3. Reaplica nas classes que o jogo já carregou.
		Map<String, Class<?>> loaded = new HashMap<>();
		for (Class<?> c : INST.getAllLoadedClasses()) if (c.getClassLoader() == knot) loaded.put(c.getName(), c);
		Method pre = method(delegate.getClass(), "getPreMixinClassBytes", 1);
		List<ClassDefinition> defs = new ArrayList<>();
		Map<Class<?>, List<String>> statics = new LinkedHashMap<>();
		Map<Class<?>, List<String>> fields = new LinkedHashMap<>();
		List<String> failed = new ArrayList<>();
		for (String t : targets) {
			String name = t.replace('/', '.');
			Class<?> c = loaded.get(name);
			if (c == null) continue;
			byte[] raw = (byte[]) pre.invoke(delegate, name);
			byte[] bytes;
			try { bytes = ((IMixinTransformer) transformer).transformClassBytes(name, name, raw); }
			catch (Throwable e) { failed.add(name); Throwable r = e; while (r.getCause() != null) r = r.getCause(); log("falhou o mixin em " + name + ": " + r); continue; }
			bytes = Initial.move(name, bytes, configs, statics, fields, c);
			defs.add(new ClassDefinition(c, bytes));
		}
		long t0 = System.nanoTime();
		redefine(defs, failed);
		log("trocou " + defs.size() + " classes em " + (System.nanoTime() - t0) / 1_000_000 + " ms, " + failed.size() + " falhas");
		for (var e : statics.entrySet()) for (String m : e.getValue()) run(e.getKey(), m, null);
		if (!fields.isEmpty()) Initial.instances(fields);
	}

	static void run(Class<?> c, String m, Object on) {
		try { Method x = c.getDeclaredMethod(m); x.setAccessible(true); x.invoke(on); }
		catch (Throwable e) { Throwable r = e; while (r.getCause() != null) r = r.getCause(); log("valor inicial em " + c.getName() + "." + m + ": " + r); }
	}

	/** Tudo de uma vez; se a máquina virtual recusar, uma a uma para achar a culpada. */
	static void redefine(List<ClassDefinition> defs, List<String> failed) {
		if (defs.isEmpty()) return;
		try { INST.redefineClasses(defs.toArray(new ClassDefinition[0])); return; }
		catch (Throwable e) { log("troca em grupo recusada: " + e); }
		for (ClassDefinition d : defs)
			try { INST.redefineClasses(d); } catch (Throwable e) { failed.add(d.getDefinitionClass().getName()); log("recusada " + d.getDefinitionClass().getName() + ": " + e); }
	}
}
