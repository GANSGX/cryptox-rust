import { ZxcvbnFactory } from "@zxcvbn-ts/core";
import { adjacencyGraphs, dictionary } from "@zxcvbn-ts/language-common";

/** Меньше десяти миллионов попыток: такой пароль подберут по украденной базе за минуты. */
const MIN_GUESSES_LOG10 = 7;

const LATIN_KEYS = "`qwertyuiop[]asdfghjkl;'zxcvbnm,.";
const RUSSIAN_KEYS = "ёйцукенгшщзхъфывапролджэячсмитьбю";

/** Частые русские пароли. Английские и цифровые есть в словаре библиотеки. */
const RUSSIAN_WORDS = (
  "пароль привет любовь солнышко солнце наташа сергей максим андрей марина алексей светлана " +
  "дмитрий александр екатерина анастасия николай виктория владимир татьяна кристина денис " +
  "елена ольга юлия ирина оксана маша даша саша миша паша вова дима настя катя котенок кошка " +
  "собака спартак зенит динамо россия москва мама папа семья счастье удача люблю ангел зайка " +
  "зайчик малыш рыбка йцукен йцукенг фывапролдж доступ админ администратор секрет друзья " +
  "победа весна зима лето осень работа компьютер машина телефон самсунг крокодил бабушка"
).split(" ");

/** То же слово, набранное в другой раскладке: «пароль» превращается в «gjhjkm». */
function inLatinLayout(word: string): string {
  return [...word].map((letter) => LATIN_KEYS[RUSSIAN_KEYS.indexOf(letter)] ?? letter).join("");
}

let estimator: ZxcvbnFactory | undefined;

function loadEstimator(): ZxcvbnFactory {
  estimator ??= new ZxcvbnFactory({
    graphs: adjacencyGraphs,
    dictionary: {
      ...dictionary,
      russian: [...RUSSIAN_WORDS, ...RUSSIAN_WORDS.map(inLatinLayout)],
    },
  });
  return estimator;
}

/** Легко ли угадать пароль. `personal`: имя, логин и почта владельца. */
export function isEasyToGuess(password: string, personal: string[]): boolean {
  const known = personal
    .flatMap((value) => value.toLowerCase().split(/[^a-zа-яё0-9]+/))
    .filter((word) => word.length > 2);
  const { guessesLog10 } = loadEstimator().check(password, ["cryptox", ...known]);
  return guessesLog10 < MIN_GUESSES_LOG10;
}
