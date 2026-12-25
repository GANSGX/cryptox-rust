import { ZxcvbnFactory } from "@zxcvbn-ts/core";
import { adjacencyGraphs, dictionary } from "@zxcvbn-ts/language-common";
import russianWords from "@zxcvbn-ts/language-ru/dist/commonWords.json.mjs";
import russianNames from "@zxcvbn-ts/language-ru/dist/firstnames.json.mjs";
import russianSurnames from "@zxcvbn-ts/language-ru/dist/lastnames.json.mjs";

/** Слово, год и знак дают около восьми: такой пароль подбирают в первую очередь. */
const MIN_GUESSES_LOG10 = 9;
/** Восемь случайных знаков угадать по словарю нельзя, для них хватает и этого. */
const MIN_RANDOM_GUESSES_LOG10 = 8;
/** Более короткие слова попадаются и среди случайных знаков. */
const MIN_WORD_LENGTH = 4;

const LATIN_KEYS = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
const RUSSIAN_KEYS = "ёйцукенгшщзхъфывапролджэячсмитьбю";

/** Русские слова в словаре библиотеки записаны латиницей: «пароль» там `parol`. */
const LATIN_LETTERS: Record<string, string> = {
  а: "a", б: "b", в: "v", г: "g", д: "d", е: "e", ё: "e", ж: "zh", з: "z", и: "i", й: "y",
  к: "k", л: "l", м: "m", н: "n", о: "o", п: "p", р: "r", с: "s", т: "t", у: "u", ф: "f",
  х: "kh", ц: "ts", ч: "ch", ш: "sh", щ: "shch", ъ: "", ы: "y", ь: "", э: "e", ю: "yu", я: "ya",
};

/** Частые пароли, которых в словарях библиотеки нет. */
const RUSSIAN_PASSWORDS = (
  "privet lyubov solnyshko natasha sergey masha dasha sasha misha pasha vova dima nastya katya " +
  "kotenok kotik spartak zenit dinamo moskva rossiya zayka zaychik malysh rybka admin samsung " +
  "telegram whatsapp vkontakte yandex google sberbank tinkoff gazprom rosneft alfabank megafon " +
  "beeline wildberries ozon avito ekaterinburg novosibirsk peterburg krasnodar chelyabinsk"
).split(" ");

function inLatinLetters(text: string): string {
  return [...text.toLowerCase()].map((letter) => LATIN_LETTERS[letter] ?? letter).join("");
}

/** Русское слово, набранное в английской раскладке: `gjhjkm` это «пароль». */
function inRussianLayout(text: string): string {
  return [...text.toLowerCase()].map((key) => RUSSIAN_KEYS[LATIN_KEYS.indexOf(key)] ?? key).join("");
}

/** Одно слово, по краям от него до четырех цифр и до двух знаков: «Telegram2026!». */
const DECORATED_WORD = /^[^a-z]{0,6}([A-Z]?[a-z]+|[A-Z]+)[^a-z]{0,6}$/i;
/** Более длинное слово уже похоже на несколько слов подряд. */
const MAX_SINGLE_WORD_LENGTH = 13;

/**
 * Марок, городов и фамилий больше, чем в любом словаре, а подбирают их именно с годом и знаком
 * на краях. Поэтому такой пароль слаб, даже если само слово словарю неизвестно.
 */
function isDecoratedWord(password: string): boolean {
  const word = DECORATED_WORD.exec(password)?.[1] ?? "";
  const isPlain = /^([A-Z]?[a-z]+|[A-Z]+)$/.test(word);
  return isPlain && word.length >= MIN_WORD_LENGTH && word.length <= MAX_SINGLE_WORD_LENGTH;
}

let estimator: ZxcvbnFactory | undefined;

function loadEstimator(): ZxcvbnFactory {
  estimator ??= new ZxcvbnFactory({
    graphs: adjacencyGraphs,
    dictionary: {
      ...dictionary,
      russianPasswords: RUSSIAN_PASSWORDS,
      russianWords,
      russianNames,
      russianSurnames,
    },
  });
  return estimator;
}

/** Легко ли угадать пароль. `personal`: имя, логин и почта владельца. */
export function isEasyToGuess(password: string, personal: string[]): boolean {
  const known = personal
    .flatMap((value) => value.toLowerCase().split(/[^a-zа-яё0-9]+/))
    .filter((word) => word.length > 2);
  const words = ["cryptox", ...known, ...known.map(inLatinLetters)];
  const isGuessed = (spelling: string, minWord: number, minRandom: number) => {
    const { guessesLog10, sequence } = loadEstimator().check(spelling, words);
    const isRandom = sequence.every(
      ({ pattern, token }) => pattern === "bruteforce" || token.length < minWord,
    );
    return guessesLog10 < (isRandom ? minRandom : MIN_GUESSES_LOG10);
  };
  // Вторая запись нужна только для поиска слов: длина у нее уже другая
  return (
    isDecoratedWord(password) ||
    isGuessed(password, MIN_WORD_LENGTH, MIN_RANDOM_GUESSES_LOG10) ||
    isGuessed(inLatinLetters(inRussianLayout(password)), MIN_WORD_LENGTH + 1, 0)
  );
}
