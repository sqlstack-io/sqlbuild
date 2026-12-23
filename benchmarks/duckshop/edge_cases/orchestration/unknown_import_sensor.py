from sqlbuild.orchestration import jobb, sensor


@sensor(description="Check orders.")
def unknown_import_sensor(ctx):
    return jobb("orders_job")
