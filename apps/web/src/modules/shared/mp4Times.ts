import { boxesIn, leadingBoxes, type Box } from "./mediaBoxes";

const TIMED_BOXES = new Set(["mvhd", "tkhd", "mdhd"]);
const PARENTS = new Set(["moov", "trak", "mdia"]);

function eraseIn(bytes: Uint8Array, boxes: Box[]): void {
  for (const box of boxes) {
    if (PARENTS.has(box.type)) eraseIn(bytes, boxesIn(bytes, box.start, box.end));
    if (!TIMED_BOXES.has(box.type)) continue;
    // Сразу после версии идут время создания и правки, в новой версии они вдвое длиннее
    const length = bytes[box.start] === 1 ? 16 : 8;
    bytes.fill(0, box.start + 4, box.start + 4 + length);
  }
}

/** Стирает из MP4 и MOV время создания. Меняет сами данные, размер остаётся прежним. */
export function eraseMp4Times(bytes: Uint8Array): void {
  eraseIn(bytes, leadingBoxes(bytes));
}
