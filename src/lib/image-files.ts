const IMAGE_FILE = /\.(png|jpe?g|webp|gif|bmp)$/i;

export const isImageFile = (name: string): boolean => IMAGE_FILE.test(name);

export const isPngFile = (name: string): boolean => /\.png$/i.test(name);
