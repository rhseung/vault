import jsQR from "jsqr";

// 보이는 탭을 찍어 그 안의 QR 하나를 읽는다. 찍은 이미지는 메모리에서만 쓰고 버린다.
export async function scanVisibleTab(): Promise<string | undefined> {
  const shot = await browser.tabs.captureVisibleTab({ format: "png" });
  const image = new Image();
  image.src = shot;
  await image.decode();
  const canvas = new OffscreenCanvas(image.naturalWidth, image.naturalHeight);
  const context = canvas.getContext("2d");
  if (context === null) {
    return undefined;
  }
  context.drawImage(image, 0, 0);
  const pixels = context.getImageData(0, 0, canvas.width, canvas.height);
  return jsQR(pixels.data, pixels.width, pixels.height)?.data;
}
