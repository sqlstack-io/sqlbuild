"""Function executor diagnostic codes and resource types."""

from sqlbuild._native import CompiledResourceType

FUNCTION_TARGET_INVALID_CODE: str = "F001"
FUNCTION_PYTHON_UNSUPPORTED_CODE: str = "F002"
FUNCTION_TABLE_UNSUPPORTED_CODE: str = "F003"
FUNCTION_EXECUTION_FAILED_CODE: str = "F004"
FUNCTION_ENTRY_MISSING_CODE: str = "F005"

FUNCTION_RESOURCE_TYPES: frozenset[str] = frozenset(
    {CompiledResourceType.UDF, CompiledResourceType.TABLE_FN}
)
