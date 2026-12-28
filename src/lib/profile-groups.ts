const NRC_GROUP_NAMES = ["nrc", "noriskclient", "norisk client"];

export function isNrcGroup(group: string | null): boolean {
  return !!group && NRC_GROUP_NAMES.includes(group.toLowerCase());
}

export function isInGroup(group: string | null, groupId: string): boolean {
  if (groupId === "all") return true;
  if (groupId === "nrc") return isNrcGroup(group);
  return group?.toLowerCase() === groupId;
}
