"""Только для добровольной установки и локальной работы GigaAM.

Установщик и распознавание разделены. Передаём PCM через канал stdin,
чтобы не записывать диктовку во временные файлы и не запускать FFmpeg.
Совместим с ревизией GigaAM, указанной в gigaam.rs.
"""
import hashlib
import json
import os
from pathlib import Path
import sys
import urllib.request

# Имена, размеры и контрольные суммы из GigaAM и метаданных исходного CDN.
FILES = {
    "v4_rnnt": [
        ("v4_rnnt.ckpt", 486368170, "af1027b4fa8b306c7aa1974e4b740fe0"),
        ("v4_rnnt_raw_tokenizer.model", 15374, "58ab6185c082a8ad62b2250fe46f89b4"),
        ("v4_rnnt_e2e_tokenizer.model", 14686, "46a2e5a3bad25417164af58f934180e8"),
    ],
    "v3_e2e_rnnt": [
        ("v3_e2e_rnnt.ckpt", 448929252, "2730de7545ac43ad256485a462b0a27a"),
        ("v3_e2e_rnnt_tokenizer.model", 255336, "3b3bf8370e882885d79731592fc99f98"),
    ]
}


def matches(path, size, digest):
    if not path.is_file() or path.stat().st_size != size:
        return False
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "md5").hexdigest() == digest


def install(directory, name):
    """Скачиваем только заранее заданные файлы и проверяем до переименования."""
    directory.mkdir(exist_ok=True, parents=True)
    total = sum(size for _, size, _ in FILES[name])
    downloaded = 0
    for filename, size, digest in FILES[name]:
        path = directory / filename
        if matches(path, size, digest):
            downloaded += size
            continue
        partial = directory / (filename + ".part")
        url = "https://cdn.chatwm.opensmodel.sberdevices.ru/GigaAM/" + filename
        with urllib.request.urlopen(url, timeout=60) as source, partial.open("wb") as target:
            while chunk := source.read(1024 * 256):
                target.write(chunk)
                downloaded += len(chunk)
                print(downloaded, total, flush=True)
        if not matches(partial, size, digest):
            partial.unlink(missing_ok=True)
            raise ValueError(f"Контрольная сумма файла {filename} не совпала")
        os.replace(partial, path)
    # Отметка установки появляется только после пробной загрузки в память.
    local_model(directory, name)
    (directory / "ready").write_text(name, encoding="utf-8")


def local_model(directory, name):
    """В режиме распознавания запрещаем даже попытку докачать недостающие данные."""
    import gigaam

    def offline(url, destination, *args, **kwargs):
        if not os.path.isfile(destination):
            raise FileNotFoundError("Не хватает файлов. Повторите установку модели.")
        return destination

    gigaam._download_file = offline
    for filename, size, digest in FILES[name]:
        if not matches(directory / filename, size, digest):
            raise ValueError(f"Проверьте файл {filename} и повторите установку")
    return gigaam.load_model(name, device="cpu", download_root=str(directory), fp16_encoder=False)


def recognize(directory, name, threads):
    import torch

    torch.set_num_threads(threads)
    model = local_model(directory, name)
    # Rust уже подготовил одноканальный звук 16 кГц. Заменяем только загрузчик
    # пути в этой локальной копии Python, вызов transcribe остаётся штатным.
    def prepare(pcm, max_samples=None):
        data = torch.frombuffer(bytearray(pcm), dtype=torch.float32)
        return data.unsqueeze(0), torch.tensor([data.numel()], dtype=torch.long)

    model.prepare_wav = prepare
    cursor = 0
    with torch.inference_mode():
        while chunk := sys.stdin.buffer.read(25 * 16000 * 4):
            # Короткий хвост дополняем тишиной для окна STFT.
            # Метки времени по-прежнему относятся к исходному PCM.
            answer = model.transcribe(chunk.ljust(8000 * 4, b"\0"))
            # У v4 есть две головы, e2e выдаёт текст с пунктуацией.
            if isinstance(answer, dict):
                answer = answer["e2e"]
            end = cursor + len(chunk) // 4
            print("TG " + json.dumps([cursor / 16000, end / 16000, answer.text]), flush=True)
            cursor = end


if __name__ == "__main__":
    action, base, name, threads = sys.argv[1:]
    if name not in FILES:
        raise ValueError("Неизвестная версия GigaAM")
    if action == "install":
        install(Path(base), name)
    elif action == "run":
        recognize(Path(base), name, int(threads))
