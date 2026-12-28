import type { ProjectType } from "./api";

/** Categorias do Modrinth que valem um filtro, por tipo de projeto. */
export const categories: Record<ProjectType, [id: string, label: string][]> = {
  modpack: [
    ["adventure", "Aventura"],
    ["optimization", "Otimização"],
    ["technology", "Tecnologia"],
    ["magic", "Magia"],
    ["quests", "Missões"],
    ["combat", "Combate"],
    ["challenging", "Desafiador"],
    ["multiplayer", "Multiplayer"],
    ["lightweight", "Leve"],
  ],
  mod: [
    ["optimization", "Otimização"],
    ["adventure", "Aventura"],
    ["technology", "Tecnologia"],
    ["magic", "Magia"],
    ["mobs", "Criaturas"],
    ["worldgen", "Geração de mundo"],
    ["decoration", "Decoração"],
    ["equipment", "Equipamentos"],
    ["storage", "Armazenamento"],
    ["food", "Comida"],
    ["utility", "Utilidades"],
  ],
  resourcepack: [
    ["vanilla-like", "Estilo original"],
    ["realistic", "Realista"],
    ["simplistic", "Simples"],
    ["themed", "Temático"],
    ["decoration", "Decoração"],
    ["combat", "Combate"],
    ["tweaks", "Ajustes"],
  ],
  shader: [
    ["realistic", "Realista"],
    ["semi-realistic", "Semirrealista"],
    ["fantasy", "Fantasia"],
    ["cartoon", "Cartum"],
    ["vanilla-like", "Estilo original"],
  ],
};

const labels = new Map(Object.values(categories).flat());

/** Nomes em português das categorias conhecidas de um projeto. */
export const categoryLabels = (ids: string[]) => ids.flatMap((id) => labels.get(id) ?? []);
