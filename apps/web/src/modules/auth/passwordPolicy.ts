import { isEasyToGuess } from "./commonPasswords";

export type AuthView =
  | "login"
  | "register"
  | "recovery-issued"
  | "recover-password";

export type UsernameStatus =
  | "idle"
  | "checking"
  | "available"
  | "taken"
  | "invalid";

export interface PasswordEvaluation {
  ruleNoBadDigits: boolean;
  missingRequirements: string[];
  isPasswordFullyValid: boolean;
  bar1Fill: number;
  bar2Fill: number;
  bar3Fill: number;
}

function detectSequentialDigits(pwd: string): boolean {
  for (let i = 0; i + 2 < pwd.length; i++) {
    const a = pwd.charCodeAt(i);
    const b = pwd.charCodeAt(i + 1);
    const c = pwd.charCodeAt(i + 2);
    const isDig =
      a >= 48 && a <= 57 && b >= 48 && b <= 57 && c >= 48 && c <= 57;
    if (isDig && ((b - a === 1 && c - b === 1) || (a - b === 1 && b - c === 1))) {
      return true;
    }
  }
  return false;
}

/** Латиница, цифры, пробел и знаки с обычной клавиатуры. */
const LATIN_ONLY = /^[ -~]*$/;

/** `personal`: имя, логин и почта, по ним пароль угадывают в первую очередь. */
export function evaluatePasswordStrength(
  regPassword: string,
  personal: string[] = [],
): PasswordEvaluation {
  const ruleLength = regPassword.length >= 8;
  const ruleCase = /[A-Z]/.test(regPassword) && /[a-z]/.test(regPassword);
  const ruleDigit = /[0-9]/.test(regPassword);
  const ruleSpecial = /[!-/:-@[-`{-~]/.test(regPassword);

  const hasRepeatingDigits = /(\d)\1/.test(regPassword);
  const hasSequentialDigits = detectSequentialDigits(regPassword);
  const ruleNoBadDigits = !hasRepeatingDigits && !hasSequentialDigits;

  const missingRequirements: string[] = [];
  if (!LATIN_ONLY.test(regPassword)) missingRequirements.push("только латиница, цифры и знаки");
  if (hasRepeatingDigits) {
    missingRequirements.push("без одинаковых цифр подряд (11, 00)");
  } else if (hasSequentialDigits) {
    missingRequirements.push("без идущих подряд цифр (123, 321)");
  }
  if (!ruleLength) missingRequirements.push("минимум 8 символов");
  if (!ruleCase) missingRequirements.push("заглавная и строчная буква");
  if (!ruleDigit) missingRequirements.push("цифра");
  if (!ruleSpecial) missingRequirements.push("спецсимвол (!@#$%)");

  // Правила выше выполняет и «Password1!», поэтому пароль сверяется еще и со словарем
  const isTooCommon = missingRequirements.length === 0 && isEasyToGuess(regPassword, personal);
  if (isTooCommon) missingRequirements.push("ещё символов, этот пароль легко угадать");

  const isPasswordFullyValid = missingRequirements.length === 0;

  let totalScorePercent = 0;
  if (regPassword) {
    let pts = Math.min(60, Math.round((regPassword.length / 8) * 60));
    if (ruleCase) pts += 60;
    if (ruleDigit) pts += 60;
    if (ruleSpecial) pts += 60;
    if (ruleLength && ruleNoBadDigits) pts += 60;
    if (!ruleNoBadDigits || isTooCommon) pts = Math.min(pts, 130);
    totalScorePercent = Math.min(300, pts);
  }

  return {
    ruleNoBadDigits,
    missingRequirements,
    isPasswordFullyValid,
    bar1Fill: Math.min(100, Math.max(0, totalScorePercent)),
    bar2Fill: Math.min(100, Math.max(0, totalScorePercent - 100)),
    bar3Fill: Math.min(100, Math.max(0, totalScorePercent - 200)),
  };
}
