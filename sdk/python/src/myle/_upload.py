# Copied by sdk/generator from sdk/generator/templates/python/myle/_upload.py: edit the template.
"""The files a call can send (``multipart/form-data``): what a ``file`` parameter takes, and the parts it becomes.

The file is read into memory before the first attempt: a call is retried with the same bytes."""

from __future__ import annotations

import asyncio
import os
from collections.abc import Mapping
from pathlib import Path
from typing import IO, Any, Union

from ._exceptions import MyleError

FileInput = Union[bytes, bytearray, memoryview, str, "os.PathLike[str]", IO[bytes]]
"""A file to send: its bytes (``bytes``, ``bytearray``, ``memoryview``), a path on disk (``str`` or ``pathlib.Path``), or
a file opened in binary mode (``open(path, "rb")``, ``io.BytesIO``: any object with ``read()`` returning bytes)."""

OCTET_STREAM = "application/octet-stream"


def _text(value: Any) -> str:
    return "true" if value is True else "false" if value is False else str(value)


def _read(file: FileInput) -> tuple[bytes, str | None]:
    """The file's bytes and its own name (the path's last component, an opened file's), if it has one."""
    if isinstance(file, (bytes, bytearray, memoryview)):
        return bytes(file), None
    if isinstance(file, (str, os.PathLike)):
        path = Path(file)
        return path.read_bytes(), path.name or None
    read = getattr(file, "read", None)
    if read is None:
        raise MyleError(f"A file to send is bytes, a path or a binary file object, not {type(file).__name__}")
    content = read()
    if isinstance(content, str):
        raise MyleError("A file to send must be opened in binary mode ('rb'), not text mode")
    name = getattr(file, "name", None)
    return bytes(content), os.path.basename(name) if isinstance(name, str) and name else None


def multipart(file_field: str, file: FileInput | None, fields: Mapping[str, Any]) -> tuple[dict[str, str], dict[str, Any]]:
    """The parts of a call that sends a file: (the simple fields as text, the file part for httpx's ``files=``).

    The file part's name is the ``filename`` field when the call gives one, else the file's own name, else ``file``.
    """
    data = {name: _text(value) for name, value in fields.items() if value is not None}
    if file is None:
        return data, {}
    content, own = _read(file)
    return data, {file_field: (data.get("filename") or own or "file", content, OCTET_STREAM)}


async def amultipart(
    file_field: str, file: FileInput | None, fields: Mapping[str, Any]
) -> tuple[dict[str, str], dict[str, Any]]:
    """``multipart`` for the async client: a path is read off the event loop."""
    return await asyncio.to_thread(multipart, file_field, file, fields)
