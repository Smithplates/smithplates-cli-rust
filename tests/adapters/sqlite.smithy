$version: "2.0"

namespace sample.store

use smithplates.codegen.sql#DerivedStruct
use smithplates.codegen.sql#sqlColumn
use smithplates.codegen.sql#sqlColumnIndex
use smithplates.codegen.sql#sqlDeriveDelete
use smithplates.codegen.sql#sqlDeriveSelectOne
use smithplates.codegen.sql#sqlPrimaryKey
use smithplates.codegen.sql#sqlService
use smithplates.codegen.sql#sqlTable

@sqlService
service Inventory {
    version: "1"
    operations: [FindItem, DeleteItem]
}

@sqlTable(name: "catalog_items")
structure Item {
    @required
    @sqlPrimaryKey
    @sqlColumn(name: "item_key")
    @sqlColumnIndex(index: 2)
    itemId: String

    @required
    @sqlPrimaryKey
    @sqlColumn(name: "warehouse_id")
    @sqlColumnIndex(index: 1)
    warehouse: Integer

    @required
    @sqlColumn(name: "display_name")
    displayName: String

    @sqlColumn(name: "in_stock")
    inStock: Boolean

    @required
    @sqlColumn(name: "is_listed")
    listed: Boolean
}

@readonly
@sqlDeriveSelectOne(targetTable: "sample.store#Item")
operation FindItem {
    input: DerivedStruct
    output: Item
}

@sqlDeriveDelete(targetTable: "sample.store#Item")
operation DeleteItem {
    input: DerivedStruct
    output := {
        @required
        deleted: Boolean
    }
}
