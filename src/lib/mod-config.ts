function isJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

export function breaksJson(fileName: string, before: string, after: string): boolean {
  return fileName.toLowerCase().endsWith(".json") && isJson(before) && !isJson(after);
}
