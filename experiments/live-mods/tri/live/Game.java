package tri.live;

import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import net.fabricmc.api.*;
import net.minecraft.*;

/** O lado do jogo: registros, teclas, recursos e a fila de pedidos. */
public final class Game implements ClientModInitializer {
	@Override
	public void onInitializeClient() {
		Path dir = Live.LOADER.getGameDir().resolve("tri-live");
		Thread t = new Thread(() -> {
			while (true) try {
				Thread.sleep(500);
				Path go = dir.resolve("go");
				if (!Files.exists(go)) continue;
				Files.delete(go);
				System.setProperty("tri.live.active", "true");
				boolean ok = false;
				try { ok = add(dir); }
				catch (Throwable e) { Throwable r = e; while (r.getCause() != null) r = r.getCause(); Live.log("ERRO " + r); e.printStackTrace(); }
				System.setProperty("tri.live.active", "false");
				Files.writeString(dir.resolve("done"), (ok ? "OK\n" : "FALHA\n") + Live.LOG);
			} catch (Throwable e) { e.printStackTrace(); }
		}, "tri-live");
		t.setDaemon(true);
		t.start();
	}

	static boolean add(Path dir) throws Exception {
		class_310 client = class_310.method_1551();
		// O mundo é salvo e fechado antes de qualquer troca, e reaberto no fim.
		String world = null;
		if (client.method_1576() != null) {
			Field session = Live.field(net.minecraft.server.MinecraftServer.class, "field_23784");
			world = ((class_32.class_5143) session.get(client.method_1576())).method_27005();
			CompletableFuture<Void> closed = new CompletableFuture<>();
			client.execute(() -> { try {
				client.field_1687.method_8525();
				client.method_18099();
				client.method_1507(new class_442());
				closed.complete(null);
			} catch (Throwable e) { closed.completeExceptionally(e); } });
			closed.get(60, TimeUnit.SECONDS);
		}
		try { return swap(client); }
		finally {
			if (world != null) { String w = world; long t0 = System.nanoTime(); client.execute(() -> client.method_41735().method_57784(w, () -> {}));
				for (int i = 0; i < 600 && client.field_1724 == null; i++) Thread.sleep(100);
				Live.log(client.field_1724 == null ? "o mundo não reabriu" : "mundo reaberto em " + (System.nanoTime() - t0) / 1_000_000 + " ms"); }
		}
	}

	static boolean swap(class_310 client) throws Exception {
		Path dir = Live.LOADER.getGameDir().resolve("tri-live");
		CompletableFuture<Void> done = new CompletableFuture<>();
		client.execute(() -> {
			CountDownLatch release = new CountDownLatch(1);
			try {
				// O servidor do mundo espera parado enquanto as classes e os registros mudam.
				var server = client.method_1576();
				if (server != null) {
					CountDownLatch still = new CountDownLatch(1);
					server.execute(() -> { still.countDown(); try { release.await(60, TimeUnit.SECONDS); } catch (InterruptedException e) { } });
					still.await(5, TimeUnit.SECONDS);
				}
				long t0 = System.nanoTime();
				Live.install(dir);
				Set<Object> before = listeners();
				registries(false);
				try {
					start("main", ModInitializer.class, ModInitializer::onInitialize);
					start("client", ClientModInitializer.class, ClientModInitializer::onInitializeClient);
				} finally { registries(true); }
				keys(client);
				Live.log("iniciou em " + (System.nanoTime() - t0) / 1_000_000 + " ms");
				late(before, client);
				done.complete(null);
			} catch (Throwable e) { done.completeExceptionally(e); }
			finally { release.countDown(); }
		});
		done.get(90, TimeUnit.SECONDS);
		long t0 = System.nanoTime();
		CompletableFuture<Void> reload = new CompletableFuture<>();
		client.execute(() -> {
			client.method_1520().method_14445();
			client.method_1521().whenComplete((v, e) -> { if (e != null) reload.completeExceptionally(e); else reload.complete(null); });
		});
		reload.get(120, TimeUnit.SECONDS);
		var server = client.method_1576();
		if (server != null) {
			CompletableFuture<Void> data = new CompletableFuture<>();
			server.execute(() -> {
				var packs = server.method_3836();
				packs.method_14445();
				server.method_29439(packs.method_29210()).whenComplete((v, e) -> { if (e != null) data.completeExceptionally(e); else data.complete(null); });
			});
			data.get(60, TimeUnit.SECONDS);
		}
		Live.log("recursos em " + (System.nanoTime() - t0) / 1_000_000 + " ms");
		return true;
	}

	interface Start<T> { void run(T t) throws Throwable; }
	static <T> void start(String key, Class<T> type, Start<T> run) throws Exception {
		for (var c : Live.LOADER.getEntrypointContainers(key, type))
			if (Live.added.contains(c.getProvider())) {
				String id = c.getProvider().getMetadata().getId();
				try { run.run(c.getEntrypoint()); }
				catch (Throwable e) { e.printStackTrace(); Throwable r = e; while (r.getCause() != null) r = r.getCause(); throw new IllegalStateException(key + " de " + id + ": " + r, e); }
			}
	}

	/** Abre os registros de blocos, itens etc. para acréscimos, ou os fecha. */
	static void registries(boolean close) throws Exception {
		List<Object> all = new ArrayList<>();
		all.add(class_7923.field_41167);
		for (Object r : class_7923.field_41167) all.add(r);
		Field frozen = Live.field(class_2370.class, "field_36463"), waiting = Live.field(class_2370.class, "field_40584");
		for (Object r : all) if (r instanceof class_2370<?> reg) {
			if (close) { reg.method_40276(); }
			else {
				frozen.setBoolean(reg, false);
				if (waiting.get(reg) == null && (r == class_7923.field_41175 || r == class_7923.field_41178 || r == class_7923.field_41177 || r == class_7923.field_41173 || r == class_7923.field_41181))
					waiting.set(reg, new IdentityHashMap<>());
			}
		}
	}

	static void keys(class_310 client) throws Exception {
		var options = client.field_1690;
		Field all = Live.field(class_315.class, "field_1839");
		int before = ((Object[]) all.get(options)).length;
		Class<?> impl;
		try { impl = Class.forName("net.fabricmc.fabric.impl.client.keybinding.KeyBindingRegistryImpl"); } catch (ClassNotFoundException e) { return; }
		Object next = Live.method(impl, "process", 1).invoke(null, all.get(options));
		all.set(options, next);
		int added = ((Object[]) next).length - before;
		if (added > 0) { Live.log(added + " teclas novas"); options.method_1636(); class_304.method_1426(); }
	}

	/** Todos os ouvintes de eventos do Fabric. */
	static Set<Object> listeners() throws Exception {
		Set<Object> s = Collections.newSetFromMap(new IdentityHashMap<>());
		for (String[] e : EVENTS) for (Object h : handlers(e)) s.add(h);
		return s;
	}
	static final String[][] EVENTS = {
		{"net.fabricmc.fabric.api.event.lifecycle.v1.ServerLifecycleEvents", "SERVER_STARTING", "server"},
		{"net.fabricmc.fabric.api.event.lifecycle.v1.ServerLifecycleEvents", "SERVER_STARTED", "server"},
		{"net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientLifecycleEvents", "CLIENT_STARTED", "client"},
	};
	static Object[] handlers(String[] e) throws Exception {
		try {
			Object event = Live.field(Class.forName(e[0]), e[1]).get(null);
			return (Object[]) Live.field(event.getClass(), "handlers").get(event);
		} catch (ClassNotFoundException x) { return new Object[0]; }
	}
	/** Avisa os mods novos do que já aconteceu: o jogo abriu, o mundo abriu. */
	static void late(Set<Object> before, class_310 client) throws Exception {
		for (String[] e : EVENTS) for (Object h : handlers(e)) if (!before.contains(h)) {
			Object arg = e[2].equals("client") ? client : client.method_1576();
			if (arg == null) continue;
			for (Class<?> i : interfaces(h.getClass())) for (Method m : i.getMethods())
				if (Modifier.isAbstract(m.getModifiers()) && m.getParameterCount() == 1 && m.getParameterTypes()[0].isInstance(arg)) { m.setAccessible(true); m.invoke(h, arg); }
		}
	}
	static List<Class<?>> interfaces(Class<?> c) { List<Class<?>> l = new ArrayList<>(); for (; c != null; c = c.getSuperclass()) l.addAll(List.of(c.getInterfaces())); return l; }
}
