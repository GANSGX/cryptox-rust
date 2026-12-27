import { cleanEmbeddedImage } from "./embeddedImage";
import { decodeXml, editAttributes, encodeXml, localName, removeComments, removeElements, withoutFolders } from "./xmlEdit";

/** Служебные данные редакторов: Inkscape пишет туда путь к файлу, Illustrator целый проект. */
const EDITOR_ELEMENTS = ["metadata", "namedview", "pgf", "xmpmeta", "RDF"];
const EDITOR_PREFIX = /^(?:inkscape|sodipodi):/;

/** Убирает из SVG автора и следы редактора. Рисунок не меняется. */
export function cleanSvg(bytes: Uint8Array): Uint8Array | null {
  const source = decodeXml(bytes);
  if (source === null) return null;
  const xml = removeElements(removeComments(source), EDITOR_ELEMENTS);
  let isClean = true;
  const next = editAttributes(xml, (name, value) => {
    if (EDITOR_PREFIX.test(name)) return null;
    if (localName(name) !== "href" || !value.startsWith("data:")) return withoutFolders(value);
    const image = cleanEmbeddedImage(value);
    if (image === null) isClean = false;
    return image;
  });
  return isClean ? encodeXml(next) : null;
}
