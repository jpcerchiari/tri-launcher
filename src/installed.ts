import { type ContentItem, type Details, contentDetails, readContent } from "./api";

/**
 * Projetos do Modrinth que a instância já tem, inclusive os do modpack. O valor
 * diz se o projeto ainda espera o jogo reiniciar.
 */
export async function installedProjects(id: string) {
  const { items, pending } = await readContent(id);
  const details = await contentDetails(id).catch((): Record<string, Details> => ({}));
  const projectOf = ({ project, sha1 }: ContentItem) => project ?? details[sha1]?.id;
  const projects = new Map<string, boolean>();
  for (const [list, queued] of [
    [pending.add, true],
    [items, false],
  ] as const) {
    for (const project of list.map(projectOf)) if (project) projects.set(project, queued);
  }
  return projects;
}
