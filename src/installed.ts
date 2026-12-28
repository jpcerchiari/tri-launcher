import { type Details, contentDetails, readContent } from "./api";

/** Projetos do Modrinth que a instância já tem, inclusive os do modpack. */
export async function installedProjects(id: string) {
  const { items, pending } = await readContent(id);
  const details = await contentDetails(id).catch(() => ({}));
  return new Set([
    ...[...items, ...pending.add].flatMap(({ project }) => project ?? []),
    ...Object.values<Details>(details).map((project) => project.id),
  ]);
}
