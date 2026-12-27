/** Правки XML без разбора в дерево: всё, что не трогаем, остаётся в файле буква в букву. */

const TAG = /<([^\s!?/>=]+)((?:\s+[^\s=>/]+\s*=\s*(?:"[^"]*"|'[^']*'))+)(\s*\/?>)/g;
/** Адрес, стиль и вид ячейки. В большой таблице их миллионы, а имён там не бывает. */
const CELL = /^(?:\s[rst]="\w*")+$/;
const ATTRIBUTE = /(\s+)([^\s=>/]+)(\s*=\s*)("[^"]*"|'[^']*')/g;

/** Имя без сокращения пространства имён: `w:author` это `author`. */
export const localName = (name: string) => name.slice(name.indexOf(":") + 1);

/** Новое значение свойства. `null` убирает его. */
export type AttributeRule = (name: string, value: string, tag: string) => string | null;

export function editAttributes(xml: string, rule: AttributeRule): string {
  return xml.replace(TAG, (whole: string, tag: string, attributes: string, end: string) => {
    if (CELL.test(attributes)) return whole;
    const edited = attributes.replace(
      ATTRIBUTE,
      (attribute: string, space: string, name: string, equals: string, quoted: string) => {
        const value = quoted.slice(1, -1);
        const next = rule(name, value, localName(tag));
        if (next === value) return attribute;
        return next === null ? "" : `${space}${name}${equals}${quoted[0]}${next}${quoted[0]}`;
      },
    );
    return `<${tag}${edited}${end}`;
  });
}

function elementPattern(names: readonly string[]): RegExp {
  const attributes = `(?:\\s+[^\\s=>/]+\\s*=\\s*(?:"[^"]*"|'[^']*'))*\\s*`;
  return new RegExp(
    `<((?:[^\\s<>/:]+:)?(?:${names.join("|")}))(${attributes})(?:/>|>([\\s\\S]*?)</\\1\\s*>)`,
    "g",
  );
}

/** Убирает части целиком. Внутри них не должно быть частей с тем же именем. */
export function removeElements(xml: string, names: readonly string[]): string {
  return xml.replace(elementPattern(names), "");
}

/** Меняет содержимое частей, у которых есть и начало, и конец. */
export function editElements(
  xml: string,
  names: readonly string[],
  edit: (content: string) => string,
): string {
  return xml.replace(elementPattern(names), (whole: string, tag: string, attributes: string, content?: string) =>
    content === undefined ? whole : `<${tag}${attributes}>${edit(content)}</${tag}>`,
  );
}

/** Папка на чьём-то компьютере выдаёт имя человека: `C:\Users\Ivan\`, `/home/ivan/`. */
const LOCAL_FOLDERS = [
  /file:\/{2,}(?:[^"'<>\r\n]*\/)?/gi,
  /(?<![^\s"'(=/])(?:[A-Za-z]:|\\{2,4}[^\\/"'<>|\r\n]+)(?:\\{1,2}[^\\/"'<>|\r\n]+)*\\{1,2}/g,
  /(?<![^\s"'(=])[A-Za-z]:\/(?!\/)(?:[^/"'<>|\r\n]+\/)*/g,
  /(?<![^\s"'(=])\/(?:home|Users)\/(?:[^/"'<>|\r\n]+\/)+/g,
];

/** Оставляет от пути только имя файла. */
export function withoutFolders(text: string): string {
  return LOCAL_FOLDERS.reduce((left, folder) => left.replace(folder, ""), text);
}

/** Текст документа. `null`, если это не UTF-8: другие кодировки не разбираем. */
export function decodeXml(bytes: Uint8Array): string | null {
  try {
    const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    return text.includes("\0") ? null : text;
  } catch {
    return null;
  }
}

export const encodeXml = (text: string) => new TextEncoder().encode(text);

/** Имена людей в документе. Кто есть кто остаётся понятно, а имён нет. */
export class People {
  private readonly aliases = new Map<string, string>();

  alias(name: string): string {
    if (!name) return name;
    const known = this.aliases.get(name);
    if (known) return known;
    const alias = `Author ${this.aliases.size + 1}`;
    this.aliases.set(name, alias);
    return alias;
  }

  names(): [name: string, alias: string][] {
    return [...this.aliases];
  }
}
