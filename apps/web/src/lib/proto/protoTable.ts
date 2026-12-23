import { PbfReader, PbfWriter } from "pbf";

/**
 * Кодек Protobuf по таблицам полей. Не создает функции из строк, поэтому работает
 * под строгой политикой содержимого страницы без `unsafe-eval`.
 */
export type FieldType = "string" | "uint" | "bool" | "bytes" | MessageSchema;

export interface FieldSpec {
  tag: number;
  type: FieldType;
  repeated?: boolean;
}

export interface MessageSchema {
  [field: string]: FieldSpec;
}

type RawMessage = Record<string, unknown>;

function defaultValue(spec: FieldSpec): unknown {
  if (spec.repeated) return [];
  switch (spec.type) {
    case "string":
      return "";
    case "uint":
      return 0;
    case "bool":
      return false;
    case "bytes":
      return new Uint8Array(0);
    default:
      return undefined;
  }
}

function readValue(type: FieldType, reader: PbfReader): unknown {
  switch (type) {
    case "string":
      return reader.readString();
    case "uint":
      return reader.readVarint();
    case "bool":
      return reader.readBoolean();
    case "bytes":
      // Копия: иначе маленькое поле удерживало бы в памяти весь ответ
      return reader.readBytes().slice();
    default: {
      const end = reader.readVarint() + reader.pos;
      return readMessage(type, reader, end);
    }
  }
}

function readMessage(schema: MessageSchema, reader: PbfReader, end: number): RawMessage {
  const byTag = new Map(
    Object.entries(schema).map(([name, spec]) => [spec.tag, { name, spec }]),
  );
  const result: RawMessage = {};
  for (const [name, spec] of Object.entries(schema)) {
    result[name] = defaultValue(spec);
  }
  return reader.readFields(
    (tag, target, pbf) => {
      const field = byTag.get(tag);
      if (!field) return;
      const value = readValue(field.spec.type, pbf);
      if (field.spec.repeated) {
        (target[field.name] as unknown[]).push(value);
      } else {
        target[field.name] = value;
      }
    },
    result,
    end,
  );
}

export function decodeMessage<T>(schema: MessageSchema, bytes: Uint8Array): T {
  return readMessage(schema, new PbfReader(bytes), bytes.length) as T;
}

function writeValue(
  writer: PbfWriter,
  { tag, type }: FieldSpec,
  value: unknown,
  keepEmpty: boolean,
): void {
  if (typeof type === "object") {
    if (value) writer.writeBytesField(tag, encodeMessage(type, value));
  } else if (type === "string" && typeof value === "string" && (value || keepEmpty)) {
    writer.writeStringField(tag, value);
  } else if (type === "uint" && typeof value === "number" && (value > 0 || keepEmpty)) {
    writer.writeVarintField(tag, Math.trunc(value));
  } else if (type === "bool" && (value === true || (value === false && keepEmpty))) {
    writer.writeBooleanField(tag, value);
  } else if (type === "bytes" && value instanceof Uint8Array && (value.length > 0 || keepEmpty)) {
    writer.writeBytesField(tag, value);
  }
}

/** Кодирует сообщение. Пустые одиночные поля не передаются, как в proto3. */
export function encodeMessage(schema: MessageSchema, message: object): Uint8Array {
  const writer = new PbfWriter();
  const source = message as RawMessage;
  for (const [name, spec] of Object.entries(schema)) {
    const value = source[name];
    if (spec.repeated) {
      for (const item of (value as unknown[] | undefined) ?? []) {
        writeValue(writer, spec, item, true);
      }
    } else {
      writeValue(writer, spec, value, false);
    }
  }
  return writer.finish();
}
