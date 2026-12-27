/** Части файлов HEIC и AVIF: размер, вид и содержимое, внутри которого бывают другие части. */
export interface Box {
  type: string;
  /** Где часть начинается вместе с заголовком. */
  head: number;
  /** Где начинается содержимое. */
  start: number;
  end: number;
}

/** Читает числа подряд. За концом файла бросает `RangeError`. */
export class Reader {
  private readonly view: DataView;

  constructor(
    bytes: Uint8Array,
    public offset: number,
  ) {
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  }

  uint(size: number): number {
    let value = 0;
    for (let i = 0; i < size; i += 1) {
      value = value * 256 + this.view.getUint8(this.offset);
      this.offset += 1;
    }
    return value;
  }

  type(): string {
    return String.fromCharCode(this.uint(1), this.uint(1), this.uint(1), this.uint(1));
  }
}

function boxAt(bytes: Uint8Array, head: number, limit: number): Box | null {
  if (head + 8 > limit) return null;
  const reader = new Reader(bytes, head);
  let size = reader.uint(4);
  const type = reader.type();
  if (size === 1) size = reader.uint(8);
  if (size === 0) size = limit - head;
  const end = head + size;
  return reader.offset <= end && end <= limit ? { type, head, start: reader.offset, end } : null;
}

/** Части верхнего уровня до первой неразборчивой: дальше программы дописывают своё. */
export function leadingBoxes(bytes: Uint8Array): Box[] {
  const boxes: Box[] = [];
  let box = boxAt(bytes, 0, bytes.length);
  while (box) {
    boxes.push(box);
    box = boxAt(bytes, box.end, bytes.length);
  }
  return boxes;
}

/** Все части внутри `from..to`. Если что-то не разобрать, бросает `RangeError`. */
export function boxesIn(bytes: Uint8Array, from: number, to: number): Box[] {
  const boxes: Box[] = [];
  let offset = from;
  while (offset < to) {
    const box = boxAt(bytes, offset, to);
    if (!box) throw new RangeError("Размер части");
    boxes.push(box);
    offset = box.end;
  }
  return boxes;
}

/** Превращает часть в пустое место. Адреса остальных частей не меняются. */
export function blankBox(bytes: Uint8Array, box: Box): void {
  bytes.set([0x66, 0x72, 0x65, 0x65], box.head + 4);
  bytes.fill(0, box.start, box.end);
}
