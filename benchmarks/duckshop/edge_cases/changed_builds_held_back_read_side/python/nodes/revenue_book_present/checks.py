from python.nodes.revenue_book.asset import revenue_book
from python.nodes.shared.notes import note

from sqlbuild.checks import check


@check(depends_on=revenue_book)
def revenue_book_present(ctx):
    """The revenue book is present; skipped with it while `--changed` keeps it."""
    note("revenue_book_present")
    return ctx.pass_()
