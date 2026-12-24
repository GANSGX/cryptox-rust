// У отдельных словарей библиотеки нет описания типов, а весь набор занял бы на странице мегабайт.
declare module "@zxcvbn-ts/language-ru/dist/*" {
  const words: string[];
  export default words;
}
