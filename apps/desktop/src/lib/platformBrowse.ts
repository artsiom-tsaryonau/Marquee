/** Keep the selected facet visible even when it is outside the common shortcuts. */
export function platformShortcuts<T extends string>(platforms: readonly T[], selected: T | '', limit = 5): T[] {
  const common = platforms.slice(0, limit);
  if (selected && !common.includes(selected)) common.push(selected);
  return common;
}
