interface ImageFile {
  path: string;
  blurred: boolean;
}

export function createImageRequests<Slot extends string>(fetch: (postId: string, slot: Slot) => Promise<ImageFile>) {
  const requests = new Map<string, Promise<ImageFile>>();
  return {
    get(postId: string, slot: Slot): Promise<ImageFile> {
      const key = `${postId}:${slot}`;
      const known = requests.get(key);
      if (known) return known;
      const request = fetch(postId, slot).then(
        (file) => {
          if (file.blurred) requests.delete(key);
          return file;
        },
        (error) => {
          requests.delete(key);
          throw error;
        },
      );
      requests.set(key, request);
      return request;
    },
  };
}
