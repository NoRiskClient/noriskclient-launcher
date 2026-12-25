export function cardKeys<T>(
  cards: T[],
  projectOf: (card: T) => string | null,
  fileOf: (card: T) => string,
): Map<T, string> {
  const filesPerProject = new Map<string, number>();
  for (const card of cards) {
    const project = projectOf(card);
    if (project) filesPerProject.set(project, (filesPerProject.get(project) ?? 0) + 1);
  }
  return new Map(
    cards.map((card) => {
      const project = projectOf(card);
      const isOnlyFile = project !== null && filesPerProject.get(project) === 1;
      return [card, isOnlyFile ? `project:${project}` : `file:${fileOf(card)}`];
    }),
  );
}
