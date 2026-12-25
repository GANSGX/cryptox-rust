import type { ServiceId } from "../api";

/** Названия операций сервера: слева имя в измерениях, его выдаёт `ClientWireOp::label`. */
const OPERATIONS: Record<string, [title: string, service: ServiceId]> = {
  login_start: ["Вход: начало", "sign_in"],
  login_finish: ["Вход: проверка пароля", "sign_in"],
  register_start: ["Регистрация: начало", "sign_in"],
  register_finish: ["Регистрация: создание аккаунта", "sign_in"],
  reset_start: ["Новый пароль: начало", "sign_in"],
  reset_finish: ["Новый пароль: сохранение", "sign_in"],
  check_username: ["Свободно ли имя", "sign_in"],
  get_state: ["Список чатов", "messages"],
  search_people: ["Поиск людей", "messages"],
  chat_keys_fetch: ["Получить ключи чата", "messages"],
  chat_key_publish: ["Сохранить ключ чата", "messages"],
  message_send: ["Отправить сообщение", "messages"],
  history_fetch: ["Открыть переписку", "messages"],
  mark_read: ["Отметить прочитанным", "messages"],
  message_edit: ["Изменить сообщение", "messages"],
  message_delete: ["Удалить сообщение", "messages"],
  private_data_fetch: ["Прочитать настройки", "messages"],
  private_data_store: ["Сохранить настройки", "messages"],
  key_log_fetch: ["Проверить ключи собеседника", "messages"],
  key_log_audit: ["Проверить журнал ключей", "messages"],
  media_upload: ["Загрузить файл", "files"],
  media_fetch: ["Скачать файл", "files"],
  media_discard: ["Отменить загрузку", "files"],
};

export const operationTitle = (op: string) => OPERATIONS[op]?.[0] ?? op;
export const serviceOf = (op: string): ServiceId => OPERATIONS[op]?.[1] ?? "messages";

/** Шаги запроса: имя в коде, название и что на этом шаге происходит. */
const STEPS: Record<string, [title: string, about: string]> = {
  wait_for_thread: ["Ожидание очереди", "Сервер занят другими запросами. Если долго, не хватает процессора."],
  work: ["Обработка", "Проверка прав и сама операция."],
  disk_write: ["Запись на диск", "Данные сохраняются так, чтобы пережить отключение питания. Зависит от скорости диска."],
  key_log_write: ["Запись в журнал ключей", "Новый ключ попадает в открытый журнал, по которому приложения проверяют сервер."],
};

export const stepTitle = (name: string, op: string) => STEPS[name]?.[0] ?? (operationTitle(op) || name);
export const stepAbout = (name: string) => STEPS[name]?.[1] ?? "Весь запрос от начала до ответа.";

export const outcomeTitle = (outcome: string) =>
  ({
    done: "выполнен",
    refused: "отказано по делу: например, неверный пароль",
    limited: "отклонён: слишком много запросов",
    failed: "сервер не справился",
  })[outcome] ?? "";
