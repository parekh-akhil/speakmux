import io
import os
import queue
import re
import wave
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import sounddevice as sd
from openai import OpenAI

RATE = 16000
speech = OpenAI(
    base_url="http://127.0.0.1:8080/v1",
    api_key=os.environ["SPEAKMUX_KEY"],
)
brain = OpenAI(
    base_url=os.environ.get("LLM_URL", "http://127.0.0.1:11434/v1"),
    api_key=os.environ.get("LLM_KEY", "none"),
)
messages = [{
    "role": "system",
    "content": "You are in a spoken conversation. Answer in one to "
    "three short sentences. No lists, no symbols, no emoji.",
}]


def record():
    """Records from one Enter to the next and gives back a WAV file."""
    input("\nEnter to speak, Enter again when you are done. ")
    pieces = []

    def keep(data, *_):
        pieces.append(data.copy())

    with sd.InputStream(RATE, channels=1, dtype="int16", callback=keep):
        input("Listening... ")
    clip = io.BytesIO()
    with wave.open(clip, "wb") as out:
        out.setnchannels(1)
        out.setsampwidth(2)
        out.setframerate(RATE)
        out.writeframes(np.concatenate(pieces).tobytes())
    return clip.getvalue()


def hear(clip):
    answer = speech.audio.transcriptions.create(
        model="default-stt", file=("me.wav", clip)
    )
    return answer.text.strip()


def sentences():
    """Gives each sentence of the answer as soon as it is written."""
    stream = brain.chat.completions.create(
        model=os.environ.get("LLM_MODEL", "llama3.2"),
        messages=messages,
        stream=True,
    )
    text = ""
    for chunk in stream:
        if chunk.choices:
            text += chunk.choices[0].delta.content or ""
        while end := re.search(r"[.!?]\s", text):
            yield text[: end.end()].strip()
            text = text[end.end():]
    if text.strip():
        yield text.strip()


def say(sentence):
    return speech.audio.speech.create(
        model="default-tts",
        voice="default",
        input=sentence,
        response_format="wav",
    ).content


def play(audio):
    with wave.open(io.BytesIO(audio)) as clip:
        sound = clip.readframes(clip.getnframes())
        sd.play(np.frombuffer(sound, dtype="int16"), clip.getframerate())
        sd.wait()


def reply():
    """Speaks the answer. One sentence is made while another plays."""
    line = queue.Queue()

    def write():
        try:
            for sentence in sentences():
                line.put((sentence, pool.submit(say, sentence)))
        finally:
            line.put(None)

    writing = pool.submit(write)
    answer = []
    while item := line.get():
        sentence, audio = item
        print("Agent:", sentence)
        play(audio.result())
        answer.append(sentence)
    writing.result()  # raises what went wrong with the language model
    return " ".join(answer)


with ThreadPoolExecutor(max_workers=2) as pool:
    while True:
        heard = hear(record())
        if heard:
            print("You:  ", heard)
            messages.append({"role": "user", "content": heard})
            messages.append({"role": "assistant", "content": reply()})
