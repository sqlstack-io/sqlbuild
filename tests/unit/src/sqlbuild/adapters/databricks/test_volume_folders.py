from typing import Any

import pytest
import requests

from sqlbuild.adapters.databricks.classes.databricks_adapter import DatabricksAdapter
from sqlbuild.adapters.databricks.classes.databricks_connection import _DatabricksConnection
from sqlbuild.executor.load_sessions.classes.load_session import LoadSession
from tests.unit.src.sqlbuild.adapters.databricks._test_types import VolumeFolderRemovalTestCase

_FOLDER: str = "/Volumes/shop/raw/landing/sqlload/load 7"
_URL: str = (
    "https://shop.cloud.databricks.com/api/2.0/fs/directories/Volumes/shop/raw/landing/sqlload/"
    "load%207"
)


@pytest.mark.parametrize(
    "test_case",
    [
        VolumeFolderRemovalTestCase(
            description="an empty folder is deleted through the Files API",
            status=204,
            body="",
            expected_error=None,
        ),
        VolumeFolderRemovalTestCase(
            description="a folder already gone raises the SDK's NotFound",
            status=404,
            body='{"error_code":"NOT_FOUND"}',
            expected_error="NotFound",
        ),
        VolumeFolderRemovalTestCase(
            description="a folder that still holds files is refused, naming Databricks' reason",
            status=409,
            body='{"error_code":"DIRECTORY_NOT_EMPTY"}',
            expected_error="HTTPError",
        ),
    ],
    ids=lambda case: case.description,
)
def test_given_a_staging_folder_when_the_load_session_removes_it_then_only_an_empty_one_goes(
    test_case: VolumeFolderRemovalTestCase, monkeypatch: pytest.MonkeyPatch
) -> None:
    requested: list[tuple[str, str, dict[str, str]]] = []

    def request(method: str, url: str, **kwargs: Any) -> requests.Response:
        requested.append((method, url, kwargs["headers"]))
        response: requests.Response = requests.Response()
        response.status_code = test_case.status
        response._content = test_case.body.encode()
        response.url = url
        return response

    monkeypatch.setattr(requests, "request", request)
    connection: _DatabricksConnection = _DatabricksConnection(
        object(), server_hostname="shop.cloud.databricks.com", token="t"
    )
    session: LoadSession = LoadSession(adapter=DatabricksAdapter(), connection=connection)

    raised: BaseException | None = None
    try:
        session.remove_volume_directory(path=_FOLDER)
    except Exception as error:
        raised = error

    assert requested == [("DELETE", _URL, {"Authorization": "Bearer t"})]
    assert (type(raised).__name__ if raised else None) == test_case.expected_error
    if raised is not None:
        assert test_case.body in str(raised)
